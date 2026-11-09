import unittest
from solution import normalize_workspace_path

class TestWorkspacePath(unittest.TestCase):
    def test_normalizes(self):
        self.assertEqual(normalize_workspace_path('  a\\b  '), 'a/b')
    def test_empty(self):
        self.assertEqual(normalize_workspace_path(''), '.')

if __name__ == '__main__':
    unittest.main()
