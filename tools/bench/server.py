#!/usr/bin/env python3
"""Hands one command at a time to the test copy and its answer back to the script.

    server.py PORT TOKEN_FILE

Loopback only, and every request needs the token. Standard library only.
"""
import json
import queue
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1])
with open(sys.argv[2]) as file:
    TOKEN = file.read().strip()
POLL_S = 20
ANSWER_S = 60

todo = queue.Queue()
answers = {}  # id -> [event, body]
last_id = 0
lock = threading.Lock()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, code, body=b''):
        self.send_response(code)
        self.send_header('access-control-allow-origin', 'tauri://localhost')
        self.send_header('access-control-allow-headers', 'x-bench,x-id')
        self.send_header('content-length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def known(self):
        return self.headers.get('x-bench') == TOKEN

    def do_OPTIONS(self):
        self.reply(204)

    def do_GET(self):
        """The test copy asks for its next command."""
        if not self.known():
            return self.reply(403)
        try:
            command = todo.get(timeout=POLL_S)
        except queue.Empty:
            return self.reply(204)
        try:
            self.reply(200, json.dumps(command).encode())
        except OSError:
            todo.put(command)

    def do_POST(self):
        """/done brings an answer from the test copy; anything else is a command from a script."""
        global last_id
        if not self.known():
            return self.reply(403)
        body = self.rfile.read(int(self.headers['content-length'] or 0))
        if self.path == '/done':
            waiting = answers.get(int(self.headers['x-id']))
            if waiting:
                waiting[1] = body
                waiting[0].set()
            return self.reply(200)
        command = json.loads(body)
        with lock:
            last_id += 1
            command['id'] = last_id
        waiting = answers[command['id']] = [threading.Event(), None]
        todo.put(command)
        if waiting[0].wait(command.get('timeout', ANSWER_S)):
            self.reply(200, waiting[1])
        else:
            self.reply(504, b'{"timeout":true}')
        answers.pop(command['id'], None)


ThreadingHTTPServer(('127.0.0.1', PORT), Handler).serve_forever()
