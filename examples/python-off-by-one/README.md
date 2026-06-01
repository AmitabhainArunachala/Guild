# Python Off-by-One Bounty Example

This example demonstrates a small Python bounty for `guild verify --sandbox`.

The starting implementation in `range_summary.py` is intentionally wrong: it
counts an inclusive range as `end - start`, so the pytest suite fails before the
fix. A valid solution should count both endpoints and keep the descending-range
validation behavior.

The bounty spec lives at `BOUNTY.yml` and runs the tests inside the
`python:3.12-slim` sandbox image.
