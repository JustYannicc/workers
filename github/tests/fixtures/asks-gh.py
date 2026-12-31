#!/usr/bin/env python3
"""A gh over one repository and those who have access to it.

GH_TOKEN is not a token here: it is the file with the state. `calls` in it has
what this was run with, a line each. A query is answered with what the state has
for it, in one page, and a DELETE does what GitHub does. `stored` has the names of
secrets by the path they are at.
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
    if 'user(' in asked['query']:
        who = state['users'].get(given['login'])
        kind = {'viewerIsAMember': state.get('sees_members', True)} if state['owner_is'] == 'Organization' else {}
        answer = {'data': {'r1': who, 'r2': kind}}
        if who is None:
            words = f"Could not resolve to a User with the login of '{given['login']}'."
            answer['errors'] = [{'type': 'NOT_FOUND', 'path': ['r1'], 'message': words}]
        end(json.dumps(answer), 1 if who is None else 0)
    owner = state['repository']['nameWithOwner'].split('/')[0]
    repository = dict(state['repository'], url=f"https://{state['host']}/{state['repository']['nameWithOwner']}", owner={'login': owner, 'id': 'O_' + owner, '__typename': state['owner_is'], 'viewerIsAMember': state.get('sees_members', True)}, id='R_1')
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

if args[1].startswith('orgs/'):
    if args[1].rsplit('/', 1)[1] in state['members']:
        end()
    end(json.dumps({'message': 'Not Found'}), 1, 'gh: Not Found (HTTP 404)')

path = next(arg for arg in args if arg.startswith('repos/'))
what = '/'.join(path.split('?')[0].split('/')[3:])
if '--method' not in args and re.match('(actions|environments)/', what):
    if what.endswith('/public-key'):
        end(json.dumps({'key_id': 'k_1', 'key': state['public_key']}))
    if what in state['stored']:
        rows = state['stored'][what]
        end(json.dumps({'total_count': len(rows) + state.get('hidden_names', 0), 'secrets': rows}))
    if what in state['environments']:
        end(json.dumps(state['environments'][what]))
    end(json.dumps({'message': 'Not Found'}), 1, 'gh: Not Found (HTTP 404)')
if '--method' not in args:
    end(json.dumps(state['invitations'] if '/invitations' in path else {}))

if state.get('goes_away'):
    end(code=1, stderr='gh: HTTP 502')
if state.get('forbids'):
    end(json.dumps({'message': 'SECRET-WORDS'}), 1, 'gh: SECRET-WORDS (HTTP 403)')
if '/secrets/' in what:
    where_to, name = what.rsplit('/', 1)
    rows = state['stored'][where_to]
    is_there = any(one['name'] == name for one in rows)
    one = {'name': name, 'created_at': '2026-01-01T00:00:00Z', 'updated_at': '2026-05-06T07:08:09Z'}
    state['stored'][where_to] = [other for other in rows if other['name'] != name] + [one]
    says = '204 No Content' if is_there else '201 Created'
    end(f"HTTP/2.0 {state.get('says', says)}\r\nDate: today\r\n\r\n" + ('' if is_there else '{}'))
what, who = re.fullmatch(r'repos/[^/]+/[^/]+/(collaborators|invitations)/([^/]+)', path).groups()
# With --include gh prints the status and the headers first.
if '--include' not in args:
    end(code=1, stderr='gh: the status was not asked for')
if args[2] == 'PUT':
    if who in state['members']:
        end('HTTP/2.0 204 No Content\r\nDate: today\r\n\r')
    role = json.loads(stdin)['permission'] if stdin else 'push'
    made = {
        'id': 77, 'invitee': {'login': who, 'id': state['users'][who]['databaseId']},
        'permissions': {'pull': 'read', 'push': 'write'}.get(role, role),
        'repository': {'id': state['repository']['databaseId']},
    }
    made.update(state.get('made', {}))
    end('HTTP/2.0 201 Created\r\nDate: today\r\n\r\n' + json.dumps(made))
if what == 'collaborators':
    state['people'] = [edge for edge in state['people'] if edge['node']['login'] != who]
else:
    state['invitations'] = [one for one in state['invitations'] if one['id'] != int(who)]
end(f"HTTP/2.0 {state.get('says', '204 No Content')}\r\nDate: today\r\n\r")
