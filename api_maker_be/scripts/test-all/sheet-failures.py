#!/usr/bin/env python3
"""Each failing row of a log of the API sheets, in a few lines : its id and name, the error, the address, what the answer said.

    scripts/test-all/sheet-failures.py <log> [first] [how many]
"""
import re
import sys

START = '---------------------------------------------- Test Printing Start'
END = '---------------------------------------------- Test Printing End'

text = re.sub(r'\x1b\[[0-9;]*m', '', open(sys.argv[1], errors='replace').read())
first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
count = int(sys.argv[3]) if len(sys.argv) > 3 else 40
for number, block in enumerate(text.split(START)[1:][first:first + count], first):
    block = block.split(END)[0]
    found = lambda pattern: (re.search(pattern, block) or [None, '?'])[1]
    print(f"[{number}] {found(r'Id [|] Name\s*: (.*)')[:110]}")
    print(f"    {found(r'Error\s*: (.*)')[:180]}")
    print(f"    {found(r'Final URL\s*: (.*)')[:150]}")
    messages = re.findall(r'"message": "(.*?)"', block)
    if messages:
        print('    ' + ' | '.join(message[:150] for message in messages[:3]))
