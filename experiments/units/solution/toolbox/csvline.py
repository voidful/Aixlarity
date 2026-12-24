"""One line of comma-separated values; see docs/csvline.md."""


def split(line):
    fields, at = [], 0
    while True:
        field = ""
        if line[at:at + 1] == '"':
            at += 1
            while True:
                end = line.find('"', at)
                if end < 0:
                    raise ValueError("a quote is not closed")
                field += line[at:end]
                at = end + 1
                if line[at:at + 1] != '"':
                    break
                field += '"'
                at += 1
            if line[at:at + 1] not in ("", ","):
                raise ValueError("text after a closing quote")
        else:
            end = line.find(",", at)
            end = len(line) if end < 0 else end
            field = line[at:end]
            if '"' in field:
                raise ValueError("a quote inside a field")
            at = end
        fields.append(field)
        if at >= len(line):
            return fields
        at += 1


def _quoted(field):
    special = any(c in field for c in ',"\n\r')
    if special or field.startswith(" ") or field.endswith(" "):
        return '"' + field.replace('"', '""') + '"'
    return field


def join(fields):
    if not fields:
        raise ValueError("no fields")
    return ",".join(map(_quoted, fields))
