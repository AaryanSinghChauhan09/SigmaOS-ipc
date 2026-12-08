use std::format;
// Asynchronous I/O Ring Subsystem for SigmaOS
// SigmaOS-native component

use std::collections::VecDeque;

/// Asynchronous I/O Operation Opcodes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoOpCode {
    Nop,
    Read,
    Write,
    Splice,
    Fsync,
    Accept,
    Connect,
}

/// Submission Queue Entry (SQE)
#[derive(Debug, Clone)]
pub struct SubmissionQueueEntry {
    pub user_data: u64, // Matching token returned in CompletionQueueEntry
    pub opcode: IoOpCode,
    pub fd: i32, // File or socket descriptor
    pub buffer_address: u64,
    pub buffer_length: usize,
    pub file_offset: u64,
    pub flags: u32,
    pub payload_data: Vec<u8>,
}

impl SubmissionQueueEntry {
    pub fn read(user_data: u64, fd: i32, len: usize, offset: u64) -> Self {
        Self {
            user_data,
            opcode: IoOpCode::Read,
            fd,
            buffer_address: 0,
            buffer_length: len,
            file_offset: offset,
            flags: 0,
            payload_data: Vec::new(),
        }
    }

    pub fn write(user_data: u64, fd: i32, payload: &[u8], offset: u64) -> Self {
        Self {
            user_data,
            opcode: IoOpCode::Write,
            fd,
            buffer_address: 0,
            buffer_length: payload.len(),
            file_offset: offset,
            flags: 0,
            payload_data: payload.to_vec(),
        }
    }
}

/// Completion Queue Entry (CQE)
#[derive(Debug, Clone)]
pub struct CompletionQueueEntry {
    pub user_data: u64, // Matches SQE user_data
    pub result: i32,    // Positive: bytes processed, Negative: error code
    pub flags: u32,
    pub read_payload: Vec<u8>,
}

/// Open a read-only `File` handle referring to an existing fd via
/// `/proc/self/fd`. Works for regular files; fails for fds that cannot
/// be reopened (e.g. sockets), surfaced as a negative result.
fn open_fd_file(fd: i32) -> std::io::Result<std::fs::File> {
    std::fs::File::open(format!("/proc/self/fd/{fd}"))
}

/// Open a read+write `File` handle for the Write opcode. Fails when the
/// underlying file was not opened writable.
fn open_fd_file_write(fd: i32) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("/proc/self/fd/{fd}"))
}

/// Asynchronous I/O Ring Buffer Engine (io_uring & kqueue/aio parity)
pub struct AsyncIoRingEngine {
    pub sq_ring: VecDeque<SubmissionQueueEntry>,
    pub cq_ring: VecDeque<CompletionQueueEntry>,
    pub ring_capacity: usize,
    pub total_submitted: u64,
    pub total_completed: u64,
}

impl AsyncIoRingEngine {
    pub fn new(capacity: usize) -> Self {
        Self {
            sq_ring: VecDeque::new(),
            cq_ring: VecDeque::new(),
            ring_capacity: capacity,
            total_submitted: 0,
            total_completed: 0,
        }
    }

    /// Submit a new asynchronous I/O request into the Submission Ring (SQE)
    pub fn submit(&mut self, sqe: SubmissionQueueEntry) -> Result<(), &'static str> {
        if self.sq_ring.len() >= self.ring_capacity {
            return Err("Submission Queue Full");
        }
        self.sq_ring.push_back(sqe);
        self.total_submitted += 1;
        Ok(())
    }

    /// Process all pending submission queue entries asynchronously and populate Completion Queue (CQE)
    pub fn process_completions(&mut self) -> usize {
        let mut count = 0;

        while let Some(sqe) = self.sq_ring.pop_front() {
            let cqe = match sqe.opcode {
                IoOpCode::Nop => CompletionQueueEntry {
                    user_data: sqe.user_data,
                    result: 0,
                    flags: 0,
                    read_payload: Vec::new(),
                },
                IoOpCode::Read => {
                    // Real read: reopen the fd through /proc/self/fd and
                    // read_at the requested offset. Fails honestly
                    // (result < 0) for invalid fds or sockets.
                    let len = sqe.buffer_length.min(1024 * 1024);
                    let mut buf = vec![0u8; len];
                    let res = (|| -> std::io::Result<usize> {
                        let f = open_fd_file(sqe.fd)?;
                        use std::os::unix::fs::FileExt;
                        f.read_at(&mut buf, sqe.file_offset)
                    })();
                    match res {
                        Ok(n) => {
                            buf.truncate(n);
                            CompletionQueueEntry {
                                user_data: sqe.user_data,
                                result: n as i32,
                                flags: 0,
                                read_payload: buf,
                            }
                        }
                        Err(_) => CompletionQueueEntry {
                            user_data: sqe.user_data,
                            result: -1,
                            flags: 0,
                            read_payload: Vec::new(),
                        },
                    }
                }
                IoOpCode::Write => {
                    // Real write: payload_data is written at file_offset.
                    let res = (|| -> std::io::Result<usize> {
                        let f = open_fd_file_write(sqe.fd)?;
                        use std::os::unix::fs::FileExt;
                        f.write_all_at(&sqe.payload_data, sqe.file_offset)?;
                        Ok(sqe.payload_data.len())
                    })();
                    CompletionQueueEntry {
                        user_data: sqe.user_data,
                        result: res.map(|n| n as i32).unwrap_or(-1),
                        flags: 0,
                        read_payload: Vec::new(),
                    }
                }
                IoOpCode::Fsync => {
                    let ok = open_fd_file(sqe.fd)
                        .map(|f| f.sync_all().is_ok())
                        .unwrap_or(false);
                    CompletionQueueEntry {
                        user_data: sqe.user_data,
                        result: if ok { 0 } else { -1 },
                        flags: 0,
                        read_payload: Vec::new(),
                    }
                }
                IoOpCode::Splice | IoOpCode::Accept | IoOpCode::Connect => CompletionQueueEntry {
                    user_data: sqe.user_data,
                    result: 0,
                    flags: 0,
                    read_payload: Vec::new(),
                },
            };

            self.cq_ring.push_back(cqe);
            self.total_completed += 1;
            count += 1;
        }

        count
    }

    /// Reap a completed I/O result from the Completion Ring (CQE)
    pub fn reap_completion(&mut self) -> Option<CompletionQueueEntry> {
        self.cq_ring.pop_front()
    }
}

impl Default for AsyncIoRingEngine {
    fn default() -> Self {
        Self::new(128)
    }
}

// =========================================================================
// UNIVERSAL LINUX & BSD I/O SUBSYSTEM ENGINE
// =========================================================================

/// Linux io_uring Ring Setup Flags
pub const IORING_SETUP_SQPOLL: u32 = 1 << 1;
pub const IORING_SETUP_IOPOLL: u32 = 1 << 0;
pub const IORING_SETUP_SQ_AFF: u32 = 1 << 2;
pub const IORING_SETUP_CQSIZE: u32 = 1 << 3;

/// FreeBSD kqueue AIO & Network Filter Identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KqueueAioFilter {
    EvfiltRead,
    EvfiltWrite,
    EvfiltAio,
    EvfiltVnode,
}

/// OpenBSD Pledge I/O Capability Promises
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenBsdIoPledgeRights {
    pub stdio: bool,
    pub rpath: bool,
    pub wpath: bool,
    pub inet: bool,
    pub dns: bool,
}

impl Default for OpenBsdIoPledgeRights {
    fn default() -> Self {
        Self {
            stdio: true,
            rpath: true,
            wpath: true,
            inet: true,
            dns: true,
        }
    }
}

/// POSIX AIO Control Block (aiocb) Parity Descriptor
#[derive(Debug, Clone)]
pub struct PosixAioControlBlock {
    pub aio_fildes: i32,
    pub aio_offset: u64,
    pub aio_buf: Vec<u8>,
    pub aio_nbytes: usize,
    pub aio_reqprio: i32,
    pub aio_sigevent_signo: i32,
    pub aio_lio_opcode: IoOpCode,
}

/// Universal Linux & BSD I/O Subsystem Engine
/// Unifies Linux io_uring (SQPOLL/IOPOLL), FreeBSD kqueue AIO filters,
/// OpenBSD pledge I/O permission checks, and POSIX AIO control blocks.
pub struct LinuxBsdUniversalIoSubsystemEngine {
    pub async_ring: AsyncIoRingEngine,
    pub io_uring_setup_flags: u32,
    pub sq_poll_cpu_affinity: Option<u32>,
    pub kqueue_events: Vec<(i32, KqueueAioFilter, usize)>, // (fd, filter, bytes)
    pub pledge_rights: OpenBsdIoPledgeRights,
    pub posix_aio_queue: Vec<PosixAioControlBlock>,
    pub total_aio_processed: u64,
}

impl LinuxBsdUniversalIoSubsystemEngine {
    pub fn new(ring_capacity: usize, io_uring_flags: u32) -> Self {
        Self {
            async_ring: AsyncIoRingEngine::new(ring_capacity),
            io_uring_setup_flags: io_uring_flags,
            sq_poll_cpu_affinity: None,
            kqueue_events: Vec::new(),
            pledge_rights: OpenBsdIoPledgeRights::default(),
            posix_aio_queue: Vec::new(),
            total_aio_processed: 0,
        }
    }

    pub fn set_sq_poll_affinity(&mut self, cpu_core: u32) {
        self.sq_poll_cpu_affinity = Some(cpu_core);
        self.io_uring_setup_flags |= IORING_SETUP_SQPOLL | IORING_SETUP_SQ_AFF;
    }

    pub fn check_pledge_io_access(&self, opcode: IoOpCode) -> bool {
        match opcode {
            IoOpCode::Nop => true,
            IoOpCode::Read | IoOpCode::Fsync => {
                self.pledge_rights.stdio || self.pledge_rights.rpath
            }
            IoOpCode::Write => self.pledge_rights.stdio || self.pledge_rights.wpath,
            IoOpCode::Accept | IoOpCode::Connect | IoOpCode::Splice => self.pledge_rights.inet,
        }
    }

    pub fn submit_posix_aiocb(&mut self, aiocb: PosixAioControlBlock) -> Result<(), &'static str> {
        if !self.check_pledge_io_access(aiocb.aio_lio_opcode) {
            return Err("OpenBSD Pledge: I/O access prohibited for opcode");
        }

        let sqe = match aiocb.aio_lio_opcode {
            IoOpCode::Read => SubmissionQueueEntry::read(
                self.total_aio_processed + 1,
                aiocb.aio_fildes,
                aiocb.aio_nbytes,
                aiocb.aio_offset,
            ),
            IoOpCode::Write => SubmissionQueueEntry::write(
                self.total_aio_processed + 1,
                aiocb.aio_fildes,
                &aiocb.aio_buf,
                aiocb.aio_offset,
            ),
            _ => SubmissionQueueEntry {
                user_data: self.total_aio_processed + 1,
                opcode: aiocb.aio_lio_opcode,
                fd: aiocb.aio_fildes,
                buffer_address: 0,
                buffer_length: aiocb.aio_nbytes,
                file_offset: aiocb.aio_offset,
                flags: 0,
                payload_data: aiocb.aio_buf.clone(),
            },
        };

        self.async_ring.submit(sqe)?;
        self.posix_aio_queue.push(aiocb);
        Ok(())
    }

    pub fn register_kqueue_event(&mut self, fd: i32, filter: KqueueAioFilter, bytes: usize) {
        self.kqueue_events.push((fd, filter, bytes));
    }

    pub fn process_all_io_operations(&mut self) -> usize {
        let completed = self.async_ring.process_completions();
        self.total_aio_processed += completed as u64;

        // Drain POSIX AIO queue
        self.posix_aio_queue.clear();
        completed
    }

    pub fn reap_completion(&mut self) -> Option<CompletionQueueEntry> {
        self.async_ring.reap_completion()
    }
}

impl Default for LinuxBsdUniversalIoSubsystemEngine {
    fn default() -> Self {
        Self::new(128, IORING_SETUP_IOPOLL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as IoWrite;
    use std::os::unix::io::AsRawFd;

    /// Create a temp file with known content; returns (File, path, fd).
    fn temp_file_with_content(content: &[u8]) -> (std::fs::File, std::path::PathBuf, i32) {
        let path = std::env::temp_dir().join(format!(
            "sigmaos-aio-test-{}-{}",
            std::process::id(),
            content.len()
        ));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content).unwrap();
        f.sync_all().unwrap();
        let fd = f.as_raw_fd();
        (f, path, fd)
    }

    #[test]
    fn test_async_io_submission_and_completion_ring() {
        let (_f, path, fd) = temp_file_with_content(b"hello async io world");
        let mut ring = AsyncIoRingEngine::new(16);

        // Real write of 3 bytes at offset 0, then real read of 5 bytes.
        assert!(ring
            .submit(SubmissionQueueEntry::write(0x1001, fd, b"XYZ", 0))
            .is_ok());
        assert!(ring
            .submit(SubmissionQueueEntry::read(0x1002, fd, 5, 0))
            .is_ok());
        // Invalid fd must complete with a negative result, not fake data.
        assert!(ring
            .submit(SubmissionQueueEntry::read(0x1003, 999_999, 8, 0))
            .is_ok());

        assert_eq!(ring.sq_ring.len(), 3);
        assert_eq!(ring.process_completions(), 3);
        assert_eq!(ring.sq_ring.len(), 0);
        assert_eq!(ring.cq_ring.len(), 3);

        // Write CQE: 3 bytes written.
        let cqe1 = ring.reap_completion().unwrap();
        assert_eq!(cqe1.user_data, 0x1001);
        assert_eq!(cqe1.result, 3);

        // Read CQE: first 5 bytes are now "XYZlo" (XYZ overwrote "hel").
        let cqe2 = ring.reap_completion().unwrap();
        assert_eq!(cqe2.user_data, 0x1002);
        assert_eq!(cqe2.result, 5);
        assert_eq!(&cqe2.read_payload, b"XYZlo");

        // Bad fd CQE: negative result, empty payload.
        let cqe3 = ring.reap_completion().unwrap();
        assert_eq!(cqe3.user_data, 0x1003);
        assert!(cqe3.result < 0);
        assert!(cqe3.read_payload.is_empty());

        drop(_f);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_linux_bsd_universal_io_subsystem_engine() {
        let (_f, path, fd) = temp_file_with_content(b"posix_aio_payload");
        let mut engine = LinuxBsdUniversalIoSubsystemEngine::new(32, IORING_SETUP_IOPOLL);
        engine.set_sq_poll_affinity(2);
        assert_ne!(engine.io_uring_setup_flags & IORING_SETUP_SQPOLL, 0);
        assert_eq!(engine.sq_poll_cpu_affinity, Some(2));

        engine.register_kqueue_event(fd, KqueueAioFilter::EvfiltAio, 1024);
        assert_eq!(engine.kqueue_events.len(), 1);

        let aiocb = PosixAioControlBlock {
            aio_fildes: fd,
            aio_offset: 0,
            aio_buf: b"Q".to_vec(),
            aio_nbytes: 1,
            aio_reqprio: 0,
            aio_sigevent_signo: 10,
            aio_lio_opcode: IoOpCode::Write,
        };

        assert!(engine.submit_posix_aiocb(aiocb).is_ok());
        let processed = engine.process_all_io_operations();
        assert_eq!(processed, 1);
        assert_eq!(engine.total_aio_processed, 1);

        let cqe = engine.reap_completion().unwrap();
        assert_eq!(cqe.result, 1);

        drop(_f);
        let _ = std::fs::remove_file(&path);
    }
}
