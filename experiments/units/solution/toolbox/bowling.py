"""Points of a game of bowling; see docs/bowling.md."""


def score(throws):
    if any(not 0 <= pins <= 10 for pins in throws):
        raise ValueError("a throw has 0 to 10 pins")
    total, at = 0, 0
    for frame in range(1, 11):
        first = throws[at:at + 1]
        if first == [10]:
            count, moves = 3, 1
        else:
            pair = throws[at:at + 2]
            if sum(pair) > 10:
                raise ValueError(f"frame {frame} has more than ten pins")
            count, moves = (3, 2) if sum(pair) == 10 and len(pair) == 2 else (2, 2)
        counted = throws[at:at + count]
        if len(counted) < count:
            raise ValueError("the game is not complete")
        total += sum(counted)
        if frame == 10:
            if moves == 1 and counted[1] != 10 and counted[1] + counted[2] > 10:
                raise ValueError("the last throws have more than ten pins")
            moves = count
        at += moves
    if at != len(throws):
        raise ValueError("there are throws too many")
    return total
