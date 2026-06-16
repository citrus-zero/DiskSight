import re
from collections import Counter
p = r'"([^\\"]+)"\s*=>'
text = open('src/file_classification/rules.rs', 'r', encoding='utf-8').read()
keys = re.findall(p, text)
ctr = Counter(keys)
dups = [(k, v) for k, v in ctr.items() if v > 1]
if not dups:
    print('No duplicates')
else:
    print('Duplicates found:')
    for k, v in dups:
        print(f'{k}: {v}')
    # Show lines for duplicates
    for k, v in dups:
        print('\nLocations for', k)
        for i, line in enumerate(text.splitlines(), 1):
            if f'"{k}"' in line and '=>' in line:
                print(i, line.strip())
