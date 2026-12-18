# Fix an unreliable test

Date: 2026-12-18 22:37
Roadmap: R30
Commit: 6c120c5

The test of the history rewrite failed in a few percent of its runs, when git gave a commit a short hash that has only digits. Such numbers are treated as commits only on a line that says so, and the test now does. It passed 100 times in a row.
