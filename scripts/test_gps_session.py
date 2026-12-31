import unittest
from gps_session import assess


class GpsSession(unittest.TestCase):
    dest = {'lat': -6.2010, 'lon': 106.8120}

    def test_three_moving_mock_fixes(self):
        fixes = [
            {'mock': True, 'age_s': 1, 'lat': -6.2000, 'lon': 106.8100, 't': 1},
            {'mock': True, 'age_s': 1, 'lat': -6.2005, 'lon': 106.8110, 't': 2},
            {'mock': True, 'age_s': 1, 'lat': -6.2010, 'lon': 106.8120, 't': 3},
        ]
        self.assertEqual(assess(fixes, self.dest), [])

    def test_rejects_stale_or_short(self):
        self.assertTrue(assess([], self.dest))
        stale = [
            {'mock': True, 'age_s': 9, 'lat': -6.2000, 'lon': 106.8100, 't': 1},
            {'mock': True, 'age_s': 1, 'lat': -6.2005, 'lon': 106.8110, 't': 2},
            {'mock': True, 'age_s': 1, 'lat': -6.2010, 'lon': 106.8120, 't': 3},
        ]
        self.assertIn('stale fix', assess(stale, self.dest))
