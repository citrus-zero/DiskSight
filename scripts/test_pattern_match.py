def normalized_path_byte(b):
    if b == '\\':
        return '/'
    if 'A' <= b <= 'Z':
        return chr(ord(b) + 32)
    return b


def path_contains_rule_pattern(path, pattern):
    if pattern == '':
        return True
    if len(pattern) > len(path):
        return False
    # sliding window
    for i in range(len(path) - len(pattern) + 1):
        window = path[i:i+len(pattern)]
        ok = True
        for a,b in zip(window, pattern):
            if normalized_path_byte(a) != b:
                ok = False
                break
        if ok:
            return True
    return False

path = r"C:\\Users\\Me\\Videos\\clip.ts"
pattern = "/videos/"
print('path:', path)
print('pattern:', pattern)
print('match:', path_contains_rule_pattern(path, pattern))

# also try lowercase pattern
pattern2 = "/Videos/"
print('pattern2:', pattern2)
print('match2:', path_contains_rule_pattern(path, pattern2))
