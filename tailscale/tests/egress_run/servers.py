#!/usr/bin/env python3
# Stand-ins on the host's side: each `name=address:port` argument is a TCP server that answers
# every connection with `name` and a newline, then closes.
import socket
import sys
import threading


def serve(name, address, port):
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((address, int(port)))
    server.listen(16)
    while True:
        conn, _ = server.accept()
        conn.sendall(f"{name}\n".encode())
        conn.close()


threads = []
for spec in sys.argv[1:]:
    name, rest = spec.split("=", 1)
    address, port = rest.rsplit(":", 1)
    thread = threading.Thread(target=serve, args=(name, address, port), daemon=True)
    thread.start()
    threads.append(thread)
print("ready", flush=True)
for thread in threads:
    thread.join()
