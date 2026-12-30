"""Offline regression checks for the two tree timelines."""
import unittest

from ais_tree import HERE, first, geometry, local, measure


class TreeTiming(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.before = (HERE / 'master.cjs').read_text(encoding='utf8')
        cls.after = (HERE / 'master-tree.cjs').read_text(encoding='utf8')

    def test_existing_leads_and_hold(self):
        report = measure(geometry(self.before))
        self.assertEqual(report['early'], 30)
        self.assertEqual(report['largest_lead_frames'], 106)
        self.assertEqual(report['largest_lead_label'], 'Кривые')
        self.assertEqual(report['all_tips_window'], [1115, 1175])
        self.assertEqual(report['all_tips_seconds'], 2.)

    def test_revised_endpoints_are_reached_before_or_with_labels(self):
        geo = geometry(self.after, revised=True)
        self.assertEqual(geo, geometry(self.before))
        report = measure(geo, proposed=True)
        self.assertEqual(len(report['labels']), 30)
        for row in report['labels']:
            self.assertLessEqual(row['branch_frame'], row['label_frame'], row['name'])
        self.assertEqual(report['all_tips_window'], [1088, 1175])
        self.assertEqual(report['all_full_window'], [1097, 1175])
        self.assertEqual(report['all_full_seconds'], 2.6)

    def test_letterforms_reach_the_fork_before_child_growth(self):
        for source, revised in ((self.before, False), (self.after, True)):
            report = measure(geometry(source, revised), revised)
            self.assertLess(report['root_terminal_frame'], report['root_distance_frame'])

    def test_unknown_root_or_clock_is_not_silently_accepted(self):
        for old, new in (('n<1||i===0', 'n<1'), ('(b-28)*500', '(b-28)*501'),
                         ('[218,895,61,0]', '[218,895,61,1]'),
                         ('const tips=[', 'const tips=compute([')):
            with self.subTest(old=old), self.assertRaises(ValueError):
                geometry(self.before.replace(old, new))

    def test_wipe_boundary_and_local_monotonicity(self):
        self.assertEqual(first(lambda b: b > 62.66-28), 1175)
        self.assertTrue(all(local(f) < local(f+1) for f in range(950, 1175)))


if __name__ == '__main__':
    unittest.main()
