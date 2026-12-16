#!/usr/bin/env python3
"""What `connections_of_a_file_of_cases` printed for the cases of run.sh : each way of connecting did what it says."""
import json
import sys

found = {}
for line in open(sys.argv[1], errors='replace'):
    start = line.find('{"case"')
    if start >= 0:
        case = json.loads(line[start:].strip())
        found[case['case']] = case['found']
        print(case['case'], ':', json.dumps(case['found'])[:200])


def said(case):
    return json.dumps(found.get(case, {}))


wrong = []
# As the driver of Node.js does : `require` checks the certificate, `no-verify` does not.
if 'SELF_SIGNED' not in said('require'):
    wrong.append('require : the self-signed certificate was taken')
if found.get('no-verify', {}).get('rows') != [['t']]:
    wrong.append('no-verify : not over TLS')
if found.get('disable', {}).get('rows') != [['f']]:
    wrong.append('disable : TLS is on')
if 'password authentication failed' not in said('wrong password'):
    wrong.append('wrong password : no error of the password')
for line in wrong:
    print('WRONG', line)
sys.exit(1 if wrong else 0)
