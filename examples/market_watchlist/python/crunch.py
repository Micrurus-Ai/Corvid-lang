"""The sums, in NumPy: an ordinary Python module that knows nothing of Corvid."""
import numpy as np


def summarize(prices: list[float]) -> dict[str, float]:
    values = np.array(prices)
    return {
        "average": round(float(values.mean()), 2),
        "swing": round(float(values.max() - values.min()), 2),
    }
