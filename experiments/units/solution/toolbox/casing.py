"""Names in the styles of different languages; see docs/casing.md."""


def words(text):
    result, word = [], ""
    for index, c in enumerate(text):
        after = text[index + 1:index + 2]
        begins = c.isupper() and word and (not word[-1].isupper() or after.islower())
        if not c.isalnum() or begins:
            result.append(word)
            word = ""
        if c.isalnum():
            word += c
    return [word.lower() for word in result + [word] if word]


def snake(text):
    return "_".join(words(text))


def kebab(text):
    return "-".join(words(text))


def pascal(text):
    return "".join(word[0].upper() + word[1:] for word in words(text))


def camel(text):
    return "".join(word if i == 0 else word[0].upper() + word[1:] for i, word in enumerate(words(text)))
