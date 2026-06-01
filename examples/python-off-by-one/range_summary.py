def inclusive_count(start: int, end: int) -> int:
    """Return how many integers are in the inclusive range [start, end]."""
    if end < start:
        raise ValueError("end must be greater than or equal to start")

    return end - start


def summarize_range(start: int, end: int) -> dict[str, int]:
    return {
        "start": start,
        "end": end,
        "count": inclusive_count(start, end),
    }
