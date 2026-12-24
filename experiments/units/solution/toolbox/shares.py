"""Cents by weight; see docs/shares.md."""


def share(amount, weights):
    if any(weight < 0 for weight in weights) or not any(weights):
        raise ValueError("weights must not be negative, and one must be above 0")
    if amount < 0:
        return [-part for part in share(-amount, weights)]
    total = sum(weights)
    parts = [amount * weight // total for weight in weights]
    lost = [amount * weight % total for weight in weights]
    left = amount - sum(parts)
    for index in sorted(range(len(weights)), key=lambda i: (-lost[i], i))[:left]:
        parts[index] += 1
    return parts
