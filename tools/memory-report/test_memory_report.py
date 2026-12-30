"""python test_memory_report.py"""
import unittest

import memory_report as report


def session(commit, card, streamed, rage=False):
    head = ["INFO suspect_pc::rage: Rage Mode is on: Rage { copies_go: true, reserves: true }"] if rage else []
    menu = ["system: streamed memory: 423 of 6236 MiB in use, 684 at the most, 22 MiB more kept; since", "card memory: the card's own in use 1809 MB of a budget of 15569 MB, the PC's shared with the card in use 1374 MB",
            "Windows' memory with the page file: 9000 MB left of 32595 MB (the page file may grow by 1 MB), this program has 7000 MB, the card's included"]
    play = [f"system: streamed memory: {streamed} of 6236 MiB in use, 4655 at the most, 242 MiB more kept; since",
            f"card memory: the card's own in use {card} MB of a budget of 14964 MB, the PC's shared with the card in use 1622 MB",
            f"Windows' memory with the page file: 1354 MB left of 36729 MB (the page file may grow by 7414 MB), this program has {commit} MB, the card's included; of the PC's own memory it has 6000 MB, and 900 MB are free",
            "suspect_pc::render::frames: 41.7 fps, 24.0 ms a frame, the longest 33.9 ms; 78 fps with generated ones"]
    return report.read(head + menu + play)


class Report(unittest.TestCase):
    def test_only_the_city_counts(self):
        said = {name: rest for name, *rest in report.rows(session(22400, 13029, 2459))}
        self.assertEqual(said["Reserved by the game, the card's part included"], [22400, 22400])
        self.assertEqual(said[report.OWN], [22400 - 13029] * 2)
        self.assertEqual(said["Windows can still give"], [1354, 1354])
        self.assertEqual(said["In RAM right now (working set)"], [6000, 6000])
        self.assertEqual(said["Frames a second"], [41.7, 41.7])

    def test_two_sessions_beside_each_other(self):
        text = report.table([session(22400, 13029, 2459), session(20000, 13029, 2459, rage=True)])
        self.assertIn("-2,400 (-11%)", text)
        self.assertTrue("Usual, median" in text and "Rage Mode, median" in text)

    def test_an_older_log_lacks_some_figures(self):
        got = report.read(["streamed memory: 2459 of 6236 MiB in use, 4655 at the most, 242 MiB more kept"])
        self.assertEqual([name for name, *_ in report.rows(got)], ["City data streamed in", "Streaming memory held back for later"])


if __name__ == "__main__":
    unittest.main()
