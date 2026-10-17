#!/usr/bin/env python3
"""Regressions for bounded, server-aware approaches in the synthetic mob fixture."""
import math
import struct
import unittest
from unittest.mock import patch
import mobs_smoke as fixture


class Client:
    def __init__(self, position):
        self.position = position
        self.records = [b'\x09' + bytes(33) + struct.pack('>fff', *position)]
        self.sent = []
        self.steps = []

    def application(self, packet):
        self.sent.append(packet)


class MobApproachTests(unittest.TestCase):
    def approach(self, client, target, moving=False, blocked=False):
        def pose(c, *proposed):
            self.assertLessEqual(math.dist(c.position, proposed), fixture.WALK_STEP + 1e-6)
            c.steps.append(proposed)
            if blocked:
                x, y, z = c.position
                c.records.append(b'\x10' + bytes(8) + struct.pack('>ffffffBB', x, y+1.62, z, 0, 0, 0, 1, 0))
            else:
                c.position = proposed

        def drain(c, seconds):
            if moving and seconds == 0.06:
                target[0] += 0.07

        with patch.object(fixture, 'pose', pose), patch.object(fixture, 'drain', drain), \
                patch.object(fixture, 'mob_position', lambda c, eid: target), \
                patch.object(fixture, 'barrier') as barrier:
            fixture.interact(client, 42)
            barrier.assert_called_once_with(client)

    def test_reaches_distant_wandering_mob_without_teleporting(self):
        client = Client((0.5, 4.0, 0.5))
        target = [24.5, 4.0, 0.5]
        self.approach(client, target, moving=True)
        self.assertGreater(len(client.steps), 128)
        self.assertLessEqual(math.dist(client.position, target), 1.8)
        self.assertEqual(client.sent, [b'\x21\x01' + struct.pack('>Q', 42)])

    def test_uses_authoritative_spawn_instead_of_hardcoded_origin(self):
        client = Client((100.5, 7.0, -20.5))
        self.approach(client, [101.5, 7.0, -20.5])
        self.assertEqual(client.steps, [])
        self.assertEqual(len(client.sent), 1)

    def test_server_corrections_stop_unreachable_target_with_finite_budget(self):
        client = Client((0.5, 4.0, 0.5))
        with self.assertRaisesRegex(AssertionError, 'após 512 passos'):
            self.approach(client, [1000.5, 4.0, 0.5], blocked=True)
        self.assertEqual(len(client.steps), fixture.MAX_WALK_STEPS)
        self.assertEqual(client.sent, [])
        self.assertAlmostEqual(client.mob_actor_position[0], 0.5)


if __name__ == '__main__':
    unittest.main()
