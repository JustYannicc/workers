#!/usr/bin/env python3
"""A gh over one repository and those who have access to it.

GH_TOKEN is not a token here: it is the file with the state. `calls` in it has
what this was run with, a line each. A query is answered with what the state has
for it, in one page, and a DELETE does what GitHub does.
"""
import json
import os
import re
import sys

args = sys.argv[1:]
stdin = sys.stdin.read() if '--input' in args else ''
# Signed in by `gh auth login` there is no token: the state is at home then.
where = os.environ.get('GH_TOKEN', '')
if not where.endswith('.json'):
    where = os.path.join(os.environ['HOME'], 'state.json')
with open(where, encoding='utf-8') as file:
    state = json.load(file)
state['calls'].append({'args': args, 'stdin': stdin})


def save():
    with open(where, 'w', encoding='utf-8') as file:
        json.dump(state, file)


def end(said='', code=0, stderr=''):
    save()
    print(said)
    print(stderr, file=sys.stderr)
    sys.exit(code)


def page(name, rows):
    return {name: rows, 'pageInfo': {'hasNextPage': False, 'endCursor': None}}


if args[:2] == ['auth', 'token']:
    # The last one stays.
    end(state['tokens'].pop(0) if len(state['tokens']) > 1 else state['tokens'][0])

if args[:2] == ['api', 'graphql']:
    asked = json.loads(stdin)
    given = asked['variables']
    owner = state['repository']['nameWithOwner'].split('/')[0]
    repository = dict(state['repository'], url=f"https://{state['host']}/{state['repository']['nameWithOwner']}", owner={'login': owner, 'id': 'O_' + owner, '__typename': state['owner_is']}, id='R_1')
    if 'n0' in given:
        # Which repositories the names of a list are: `known` has those of others.
        found = {'r0': repository}
        for n in range(1, len(given)):
            if f'n{n}' in given:
                name = f"{given[f'o{n}']}/{given[f'n{n}']}"
                now = state.get('known', {}).get(name, name)
                is_it = now.lower() == repository['nameWithOwner'].lower()
                found[f'r{n}'] = {'id': 'R_1' if is_it else 'R_' + now, 'nameWithOwner': now}
        end(json.dumps({'data': found}))
    if 'forks(' in asked['query']:
        repository['forks'] = page('nodes', [
            {'nameWithOwner': name, 'owner': {'login': name.split('/')[0]}} for name in state['forks']])
        repository['forks']['totalCount'] = len(state['forks']) + state.get('hidden_forks', 0)
    else:
        only = given.get('login')
        repository['collaborators'] = page('edges', [
            edge for edge in state['people'] if only in (None, edge['node']['login'])])
    end(json.dumps({'data': {'viewer': {'login': state['viewer']}, 'r0': repository}}))

path = next(arg for arg in args if arg.startswith('repos/'))
if '--method' not in args:
    end(json.dumps(state['invitations'] if '/invitations' in path else {}))

if state.get('goes_away'):
    end(code=1, stderr='gh: HTTP 502')
if state.get('forbids'):
    end(json.dumps({'message': 'SECRET-WORDS'}), 1, 'gh: SECRET-WORDS (HTTP 403)')
what, who = re.fullmatch(r'repos/[^/]+/[^/]+/(collaborators|invitations)/([^/]+)', path).groups()
if what == 'collaborators':
    state['people'] = [edge for edge in state['people'] if edge['node']['login'] != who]
else:
    state['invitations'] = [one for one in state['invitations'] if one['id'] != int(who)]
end()
