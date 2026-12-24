"""Matrices as lists of rows; see docs/matrix.md."""

from fractions import Fraction


def _checked(a):
    if not a or not a[0] or any(len(row) != len(a[0]) for row in a):
        raise ValueError("this is no matrix")
    return a


def transpose(a):
    return [list(column) for column in zip(*_checked(a))]


def multiply(a, b):
    if len(_checked(a)[0]) != len(_checked(b)):
        raise ValueError("the shapes do not fit")
    columns = transpose(b)
    return [[sum(x * y for x, y in zip(row, column)) for column in columns] for row in a]


def _solve(a):
    """The determinant, and the inverse if there is one."""
    size = len(_checked(a))
    if len(a[0]) != size:
        raise ValueError("this matrix is not square")
    rows = [
        [Fraction(x) for x in row] + [Fraction(i == j) for j in range(size)]
        for i, row in enumerate(a)
    ]
    result = Fraction(1)
    for i in range(size):
        pivot = next((j for j in range(i, size) if rows[j][i]), None)
        if pivot is None:
            return Fraction(0), None
        if pivot != i:
            rows[i], rows[pivot] = rows[pivot], rows[i]
            result = -result
        first = rows[i][i]
        result *= first
        rows[i] = [x / first for x in rows[i]]
        for j in range(size):
            if j != i:
                times = rows[j][i]
                rows[j] = [x - times * y for x, y in zip(rows[j], rows[i])]
    return result, [row[size:] for row in rows]


def determinant(a):
    return _solve(a)[0]


def inverse(a):
    found = _solve(a)[1]
    if found is None:
        raise ValueError("this matrix has no inverse")
    return found
