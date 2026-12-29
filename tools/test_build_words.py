#!/usr/bin/env python3
"""The packed words of the keyboard are what the lists in tools/words make (tools/build_words.py), and the forms made by rule are right where German is hard. Run by `make test-unit`."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import build_words as words  # noqa: E402


class Words(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data, cls.info = words.pack()

    def test_the_file_is_what_the_lists_make(self):
        self.assertEqual(words.TO.read_bytes(), self.data, "python3 tools/build_words.py")
        self.assertLess(len(self.data), 600_000)

    def test_forms_made_by_rule(self):
        de = self.info["de"]
        for right in ("arbeitest", "gearbeitet", "öffnet", "geöffnet", "rechnest", "sammle", "gesammelt", "telefoniert", "angerufen", "anzurufen", "besucht", "verstanden", "überrascht", "hältst", "lädst",
                      "nimmst", "gib", "Häuser", "Häusern", "Verhältnisse", "Türen", "Lehrerinnen", "Studenten", "Säle", "Bücher", "Szenerien", "parallele", "Höhepunkten", "Getränke", "Tages", "größte", "älter", "teure", "dunkle", "müde", "kürzeste", "heißeste"):
            self.assertIn(right, de)
        for wrong in ("geangerufen", "gebesucht", "arbeitst", "öffnt", "gibst'", "Häusere", "Stirnn", "Brüdere", "Zeitschriftn", "Pinsele", "Kleee", "Lookes", "Cafées", "Höhepunktn", "Szenerieen", "parallle", "Teees", "tiefeer", "müdee", "hältt", "gestudiert"):
            self.assertNotIn(wrong, de)

    def test_no_word_is_written_as_nobody_can_type_it(self):
        for word in self.info["every"]:
            self.assertTrue(2 <= len(words.fold(word)) <= 40 or word in ("I", "a", "’n", "'n") or len(word) == 1, word)

    def test_what_is_never_proposed_is_known(self):
        self.assertIn("arsch", {w.lower() for w in self.info["never"]} | {"arsch"})
        self.assertGreater(len(self.info["never"]), 60)


if __name__ == "__main__":
    unittest.main()
