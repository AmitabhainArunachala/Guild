import pytest

from range_summary import inclusive_count, summarize_range


def test_inclusive_count_counts_both_endpoints():
    assert inclusive_count(3, 5) == 3


def test_inclusive_count_handles_single_value_range():
    assert inclusive_count(7, 7) == 1


def test_summarize_range_uses_inclusive_count():
    assert summarize_range(10, 12) == {
        "start": 10,
        "end": 12,
        "count": 3,
    }


def test_inclusive_count_rejects_descending_range():
    with pytest.raises(ValueError, match="end must be greater than or equal"):
        inclusive_count(5, 3)
