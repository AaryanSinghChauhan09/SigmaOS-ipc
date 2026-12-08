#![forbid(unsafe_code)]
//! SigmaOS-ipc — IPC channel self-test CLI.
//!
//! Commands:
//!   selftest [--capacity N]   exercise send/recv, overflow,
//!                             timeout, close semantics and print
//!                             a pass/fail report

use sigmaos_ipc::{channel, IpcError};
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("selftest") {
        eprintln!("usage: ipc selftest [--capacity N]");
        return ExitCode::from(2);
    }
    let capacity = args
        .iter()
        .position(|a| a == "--capacity")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2);

    let mut failures = 0;
    let mut check = |name: &str, ok: bool| {
        println!("{}: {}", if ok { "PASS" } else { "FAIL" }, name);
        if !ok {
            failures += 1;
        }
    };

    // 1. basic send/recv
    let (tx, rx) = channel::<i32>(capacity);
    check("send ok", tx.send(42).is_ok());
    check("recv value", rx.recv().ok() == Some(42));

    // 2. overflow
    let (tx2, _rx2) = channel::<i32>(2);
    tx2.send(1).unwrap();
    tx2.send(2).unwrap();
    check(
        "overflow errors",
        matches!(tx2.send(3), Err(IpcError::Overflow)),
    );

    // 3. timeout on empty channel
    let (_tx3, rx3) = channel::<i32>(1);
    check(
        "recv_timeout",
        matches!(
            rx3.recv_timeout(Duration::from_millis(50)),
            Err(IpcError::RecvTimeout)
        ),
    );

    // 4. try_recv empty -> None, then value
    check("try_recv empty", rx3.try_recv().is_none());

    // 5. close -> recv errors
    let (tx4, rx4) = channel::<i32>(1);
    tx4.close();
    check(
        "closed recv errors",
        matches!(rx4.recv(), Err(IpcError::ChannelClosed)),
    );
    check(
        "closed send errors",
        matches!(tx4.send(1), Err(IpcError::ChannelClosed)),
    );

    // 6. producer thread -> consumer thread roundtrip
    let (tx5, rx5) = channel::<u64>(16);
    let producer = std::thread::spawn(move || {
        for i in 0..capacity as u64 * 4 {
            if tx5.send(i).is_err() {
                break;
            }
        }
        tx5.close();
    });
    let mut sum = 0u64;
    let mut count = 0u64;
    while let Ok(v) = rx5.recv() {
        sum += v;
        count += 1;
    }
    producer.join().unwrap();
    let expected: u64 = (0..capacity as u64 * 4).sum();
    check(
        "thread roundtrip",
        count == capacity as u64 * 4 && sum == expected,
    );

    if failures > 0 {
        eprintln!("{failures} check(s) failed");
        ExitCode::FAILURE
    } else {
        println!("all checks passed (capacity={capacity})");
        ExitCode::SUCCESS
    }
}
