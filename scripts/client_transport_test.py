#!/usr/bin/env python3
"""Valida ordenação e NACK do cliente independente usando sockets UDP locais."""
import socket
import struct
import unittest
import time
from mcpe_smoke import Client


class ClientTransportTests(unittest.TestCase):
    def test_batched_ack_uses_bounded_legacy_records_and_deduplicates(self):
        from unittest.mock import patch
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as server:
            server.bind(("127.0.0.1", 0)); server.settimeout(1)
            with patch("mcpe_smoke.time.monotonic", return_value=1.0):
                client=Client(server.getsockname()[1], ack_interval=0.02)
                try:
                    for sequence in [0, 1, 1, 2]:
                        # Frame unreliable conectado, sem payload de aplicação.
                        server.sendto(b"\x84"+sequence.to_bytes(3,"little")+b"\x00\x00\x08\x00",client.socket.getsockname())
                        client.receive()
                    self.assertEqual(client.pending_acks, {0,1,2})
                    client.flush_acks(force=True)
                    wire,_=server.recvfrom(2048)
                    self.assertEqual(wire,b"\xc0\x00\x03"+b"".join(b"\x01"+n.to_bytes(3,"little") for n in [0,1,2]))
                    self.assertFalse(client.pending_acks)
                    for sequence in range(3,67): client.acknowledge(sequence)
                    wire,_=server.recvfrom(2048)
                    self.assertEqual(len(wire),259)
                    self.assertEqual(wire[:3],b"\xc0\x00\x40")
                    self.assertFalse(client.pending_acks)
                finally: client.socket.close()

    def test_batched_ack_is_flushed_even_when_the_socket_becomes_idle(self):
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as server:
            server.bind(("127.0.0.1",0));server.settimeout(1)
            client=Client(server.getsockname()[1],ack_interval=0.05)
            try:
                server.sendto(b"\x84\x00\x00\x00\x00\x00\x08\x00",client.socket.getsockname())
                client.receive();client.receive()
                self.assertEqual(server.recvfrom(2048)[0],b"\xc0\x00\x01\x01\x00\x00\x00")
                self.assertFalse(client.pending_acks)
            finally:client.socket.close()

    def test_lost_outbound_datagram_is_retried_and_ack_removes_it(self):
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as server:
            server.bind(("127.0.0.1",0));server.settimeout(1)
            client=Client(server.getsockname()[1])
            try:
                client.application(b"\x10fixture")
                original,peer=server.recvfrom(2048)
                _,retries,wire=client.unacked[0]
                client.unacked[0]=(time.monotonic()-1,retries,wire)
                client.receive()
                repeated,_=server.recvfrom(2048)
                self.assertEqual(repeated,original)
                self.assertEqual(client.unacked[0][1],1)
                server.sendto(b"\xc0\x00\x01\x01\x00\x00\x00",peer);client.receive()
                self.assertFalse(client.unacked)
            finally:client.socket.close()

    def test_nack_retries_original_sequence_and_truncated_ack_cannot_clear_it(self):
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as server:
            server.bind(("127.0.0.1",0));server.settimeout(1)
            client=Client(server.getsockname()[1])
            try:
                client.application(b"\x10fixture")
                original,peer=server.recvfrom(2048)
                _,retries,wire=client.unacked[0]
                client.unacked[0]=(time.monotonic()-.1,retries,wire)
                server.sendto(b"\xa0\x00\x01\x01\x00\x00\x00",peer);client.receive()
                self.assertEqual(server.recvfrom(2048)[0],original)
                server.sendto(b"\xc0\x00\x01\x01\x00",peer);client.receive()
                self.assertIn(0,client.unacked)
                server.sendto(b"\xc0\x00\x01\x01\x00\x00\x00",peer);client.receive()
                self.assertFalse(client.unacked)
            finally:client.socket.close()

    def test_missing_datagram_emits_nack_and_defers_later_ordered_packets(self):
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as server:
            server.bind(("127.0.0.1",0));server.settimeout(1)
            client=Client(server.getsockname()[1])
            try:
                def packet(seq,order,body):
                    payload=b"\xfe"+body
                    return b"\x84"+seq.to_bytes(3,"little")+b"\x60"+struct.pack(">H",len(payload)*8)+seq.to_bytes(3,"little")+order.to_bytes(3,"little")+b"\x00"+payload
                server.sendto(packet(1,1,b"\x16two"),client.socket.getsockname());client.receive()
                assert client.records==[]
                ack,_=server.recvfrom(2048);nack,_=server.recvfrom(2048)
                self.assertEqual(ack,b"\xc0\x00\x01\x01\x01\x00\x00")
                self.assertEqual(nack,b"\xa0\x00\x01\x01\x00\x00\x00")
                server.sendto(packet(0,0,b"\x13one"),client.socket.getsockname());client.receive()
                self.assertEqual(client.records,[b"\x13one",b"\x16two"])
            finally:
                client.socket.close()


if __name__=="__main__":unittest.main()
