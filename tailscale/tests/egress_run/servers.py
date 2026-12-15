#!/usr/bin/env python3
# Stand-ins on the host's side, one per `kind:name=where` argument:
#   banner:NAME=ADDR:PORT  answers every connection with NAME and a newline, then closes;
#   http:NAME=ADDR:PORT    reads a request head and answers `HTTP/1.0 200` with NAME and the
#                          request line (a route's HTTP gate, or a site);
#   socks:NAME=ADDR:PORT   a SOCKS5 server without authentication that answers CONNECT with
#                          success and then an HTTP answer naming NAME and the destination (a
#                          route's SOCKS5 gate);
#   unix:NAME=PATH         a unix socket that answers every connection with NAME (a host
#                          resolver's socket, a route's LocalAPI).
# A kind prefixed `wait-` (`wait-http:NAME=ADDR:PORT`) tries to bind every 5 ms until the port is
# free, then serves and prints `bound NAME`: another user lying in wait for a port to be let go.
import os
import socket
import struct
import sys
import threading
import time


def read_head(conn):
    data = b""
    while b"\r\n\r\n" not in data and len(data) < 65536:
        chunk = conn.recv(4096)
        if not chunk:
            break
        data += chunk
    return data


def answer_http(conn, text):
    body = (text + "\n").encode()
    conn.sendall(b"HTTP/1.0 200 OK\r\nContent-Length: %d\r\n\r\n" % len(body) + body)


def handle(kind, name, conn):
    try:
        if kind == "banner" or kind == "unix":
            conn.sendall(f"{name}\n".encode())
        elif kind == "http":
            head = read_head(conn)
            line = head.split(b"\r\n", 1)[0].decode(errors="replace")
            answer_http(conn, f"{name} {line}")
        elif kind == "socks":
            greeting = conn.recv(2)
            conn.recv(greeting[1])
            conn.sendall(b"\x05\x00")
            ver, cmd, _, atyp = conn.recv(4)
            if atyp == 1:
                host = socket.inet_ntoa(conn.recv(4))
            elif atyp == 3:
                host = conn.recv(conn.recv(1)[0]).decode()
            else:
                host = socket.inet_ntop(socket.AF_INET6, conn.recv(16))
            (port,) = struct.unpack(">H", conn.recv(2))
            conn.sendall(b"\x05\x00\x00\x01\x00\x00\x00\x00\x00\x00")
            read_head(conn)
            answer_http(conn, f"{name} {host}:{port}")
    except OSError:
        pass
    finally:
        conn.close()


def bind(kind, where):
    if kind == "unix":
        os.makedirs(os.path.dirname(where), exist_ok=True)
        if os.path.exists(where):
            os.unlink(where)
        server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        server.bind(where)
    else:
        address, port = where.rsplit(":", 1)
        server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        server.bind((address, int(port)))
    server.listen(16)
    return server


def serve(kind, name, server):
    while True:
        conn, _ = server.accept()
        threading.Thread(target=handle, args=(kind, name, conn), daemon=True).start()


def lie_in_wait(kind, name, where):
    while True:
        try:
            server = bind(kind, where)
            break
        except OSError:
            time.sleep(0.005)
    print(f"bound {name}", flush=True)
    serve(kind, name, server)


threads = []
for spec in sys.argv[1:]:
    kind, rest = spec.split(":", 1)
    name, where = rest.split("=", 1)
    if kind.startswith("wait-"):
        thread = threading.Thread(target=lie_in_wait, args=(kind[5:], name, where), daemon=True)
    else:
        server = bind(kind, where)
        thread = threading.Thread(target=serve, args=(kind, name, server), daemon=True)
    thread.start()
    threads.append(thread)
print("ready", flush=True)
for thread in threads:
    thread.join()
