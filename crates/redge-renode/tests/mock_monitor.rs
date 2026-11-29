use redge_renode::Monitor;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

#[test]
fn serial_monitor_round_trip() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .write_all(b"Renode test double\r\n(monitor) ")
            .unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut command = Vec::new();
        reader.read_until(b'\r', &mut command).unwrap();
        assert_eq!(command, b"mach\r");
        socket
            .write_all(b"mach\r\n0: sensor-01\r\n(monitor) ")
            .unwrap();
    });
    let mut monitor = Monitor::connect(port).unwrap();
    assert!(monitor.execute("mach").unwrap().contains("sensor-01"));
    server.join().unwrap();
}
