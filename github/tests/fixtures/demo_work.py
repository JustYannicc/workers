"""What demo-gh.py answers when somebody works on one pull request or issue:
the REST writes and the GraphQL nodes and mutations behind them."""
import json


class Refused(Exception):
    """A GraphQL error: its type and its words."""


class Refusal(Exception):
    """A REST one: the status, the message, and the errors."""


def iso(t):
    return t.strftime('%Y-%m-%dT%H:%M:%SZ')


def oid(sha):
    return sha + '0' * (40 - len(sha))


def url_of(item):
    kind = 'pull' if item['kind'] == 'pr' else 'issues'
    return f"https://github.com/acme/{item['repo']}/{kind}/{item['number']}"


# ---- GraphQL ----

def thread_id(item, thread):
    return f"PRRT_{item['repo']}_{item['number']}_{thread['comments'][0]['fullDatabaseId']}"


def threads(graph, node_id=None):
    for item in graph.s['items']:
        for thread in item.get('threads', []):
            if thread_id(item, thread) == node_id:
                yield item, thread


def node(graph, node_id):
    """What an id is of, or nothing."""
    for item, thread in threads(graph, node_id):
        return {**thread, '__typename': 'PullRequestReviewThread', 'id': node_id, 'pullRequest': graph.item(item)}
    for its_id, item, _, row in comments(graph):
        if its_id == node_id:
            kind = row.get('__typename', 'PullRequestReviewComment')
            return {'body': row['body'], 'repository': graph.repo(item['repo']), **of_comment(graph, item, row, kind)}
    for item in graph.s['items']:
        found = graph.item(item)
        if found['id'] == node_id:
            return {**found, 'reactionGroups': reacted(graph, node_id)}
    return None


def comments(graph):
    """Each comment and review with its id and the item it is in, the list that has it, and what it is."""
    for item in graph.s['items']:
        for row in item['talk']:
            if 'fullDatabaseId' in row:
                review = row['__typename'] == 'PullRequestReview'
                yield ('PRR_' if review else 'IC_') + row['fullDatabaseId'], item, item['talk'], row
        for thread in item.get('threads', []):
            for row in thread['comments']:
                yield 'PRRC_' + row['fullDatabaseId'], item, thread['comments'], row


REACTIONS = ('THUMBS_UP', 'THUMBS_DOWN', 'LAUGH', 'HOORAY', 'CONFUSED', 'HEART', 'ROCKET', 'EYES')


def reacted(graph, node_id):
    given = graph.s.get('reactions', {}).get(node_id, {})
    return [{'content': c, 'viewerHasReacted': graph.s['login'] in given.get(c, []), 'reactors': {'totalCount': len(given.get(c, []))}} for c in REACTIONS]


def of_comment(graph, item, row, kind):
    """What GitHub says of a comment besides its words."""
    prefix, place = {'IssueComment': ('IC_', 'issuecomment-'), 'PullRequestReview': ('PRR_', 'issuecomment-'),
                     'PullRequestReviewComment': ('PRRC_', 'discussion_r')}[kind]
    node_id, author = prefix + row['fullDatabaseId'], row['author']
    mine = (author if isinstance(author, str) else author['login']) == graph.s['login']
    return {'__typename': kind, 'id': node_id, 'url': f"{url_of(item)}#{place}{row['fullDatabaseId']}", 'viewerDidAuthor': mine,
            # Who can write in a repository may change what others said there.
            'viewerCanUpdate': True, 'viewerCanDelete': kind != 'PullRequestReview', 'reactionGroups': reacted(graph, node_id)}


def edit_comment(key):
    def write(graph, now, given):
        for node_id, item, _, row in comments(graph):
            if node_id == given[key]:
                if not given['body'].strip():
                    raise Refused('UNPROCESSABLE', 'Body cannot be blank')
                row['body'] = given['body']
        return {'clientMutationId': None}
    return write


def delete_comment(graph, now, given):
    for node_id, item, rows, row in list(comments(graph)):
        if node_id == given['id']:
            rows.remove(row)
            # A thread goes with its last comment.
            item['threads'] = [t for t in item.get('threads', []) if t['comments']]
    return {'clientMutationId': None}


def react(on):
    def write(graph, now, given):
        who = graph.s.setdefault('reactions', {}).setdefault(given['subjectId'], {}).setdefault(given['content'], [])
        if on:
            who.append(graph.s['login'])
        else:
            who.remove(graph.s['login'])
        return {'clientMutationId': None}
    return write


def turn_thread(resolved):
    def write(graph, now, given):
        for _, thread in threads(graph, given['threadId']):
            thread['isResolved'] = resolved
        return {'clientMutationId': None}
    return write


def dequeue(graph, now, given):
    for item in graph.s['items']:
        if graph.item(item)['id'] == given['id']:
            item['queue'] = None
    return {'clientMutationId': None}


WRITES = {
    'resolveReviewThread': turn_thread(True),
    'unresolveReviewThread': turn_thread(False),
    'dequeuePullRequest': dequeue,
    'updateIssueComment': edit_comment('id'),
    'updatePullRequestReview': edit_comment('pullRequestReviewId'),
    'updatePullRequestReviewComment': edit_comment('pullRequestReviewCommentId'),
    'deleteIssueComment': delete_comment,
    'deletePullRequestReviewComment': delete_comment,
    'addReaction': react(True),
    'removeReaction': react(False),
}


def file_at(graph, repo, path):
    """What lies at a path: `code` of the state has it by repository."""
    return graph.s.get('code', {}).get(repo, {}).get(path)


def blob(given):
    text = given if isinstance(given, str) else given.get('text')
    return {'__typename': 'Blob', 'text': text, 'isTruncated': False}


def folder(graph, repo, path):
    """`HEAD:path`, one level of it."""
    files = {p[len(path) + 1:]: f for p, f in graph.s.get('code', {}).get(repo, {}).items() if p.startswith(path + '/')}
    if not files:
        return None
    return {'__typename': 'Tree', 'entries': [{'name': n, 'object': blob(f)} for n, f in files.items()]}


def wants(graph, repo):
    """What a repository asks of a new issue or pull request."""
    pull = file_at(graph, repo, '.github/pull_request_template.md')
    return {'isBlankIssuesEnabled': graph.s['repos'][repo].get('blank', True), 'contactLinks': graph.s['repos'][repo].get('links'),
            'pullRequestTemplates': [{'filename': 'pull_request_template.md', 'body': pull}] if pull else []}


# ---- REST ----

def asked(graph, item):
    """Those a pull request waits for, as REST names them."""
    return {'requested_reviewers': [{'login': r['requestedReviewer']['login']} for r in graph.item(item)['reviewRequests']],
            'requested_teams': [{'slug': t} for t in item.get('teams', [])]}


def reviewers(graph, now, item, method, given):
    people, teams = given['reviewers'], given.get('team_reviewers', [])
    if method == 'DELETE' and item.get('stuck'):
        raise Refusal(422, 'Could not remove requested reviewers.')
    if method == 'DELETE':
        item['asked'] = [a for a in item['asked'] if a[1] not in people]
        item['teams'] = [t for t in item.get('teams', []) if t not in teams]
    elif item['author'] in people:
        raise Refusal(422, 'Review cannot be requested from pull request author.')
    elif any(p not in ('ana', 'leo', 'mira') for p in people):
        raise Refusal(422, 'Reviews may only be requested from collaborators. One or more of the users or teams you specified is not a collaborator of the acme/shop repository.')
    else:
        # Asked again, what they said before no longer counts as an answer.
        item['talk'] = [t for t in item['talk'] if t['__typename'] != 'PullRequestReview' or t['author'] not in people]
        # Somebody can be passed over, as when a team has its members asked in its place.
        item['asked'] += [[graph.s['login'], p, iso(now)] for p in people if p not in item.get('passes', [])]
        item['teams'] = item.get('teams', []) + teams
    return {'html_url': url_of(item), **asked(graph, item)}


def assignees(item, method, names):
    # Whom somebody else assigned since it was read.
    item['assignees'] += item.pop('meanwhile', [])
    if method == 'POST':
        # Whom GitHub can't assign it passes over without a word.
        item['assignees'] += [n for n in names if n in ('ana', 'leo', 'mira') and n not in item['assignees']]
    else:
        # And whom it does not take off.
        item['assignees'] = [a for a in item['assignees'] if a not in names or a in item.get('stays', [])]
    return {'html_url': url_of(item), 'assignees': [{'login': a} for a in item['assignees']]}


def turn(item, now, state):
    if state == 'open' and item.get('gone'):
        raise Refusal(422, 'Validation Failed', {'resource': 'PullRequest', 'code': 'custom', 'field': 'state',
                                                 'message': f"state cannot be changed. The {item['head']} branch was deleted."})
    item.update(state=state.upper(), closedAt=iso(now) if state == 'closed' else None)
    return {'html_url': url_of(item)}


def update(item, given):
    # A push that comes after the worker looked.
    item['sha'] = item.pop('pushed', item['sha'])
    if given['expected_head_sha'] != oid(item['sha']):
        raise Refusal(422, 'expected head sha didn’t match current head ref.')
    if item['conflicts']:
        raise Refusal(422, 'merge conflict between base and head')
    if not item.get('behind'):
        raise Refusal(422, 'There are no new commits on the base branch.')
    item.update(behind=False, sha='abcdef1')
    return {'message': 'Updating pull request branch.', 'url': url_of(item)}


def rest(graph, now, comment, path, method, stdin):
    """The answer, or nothing when it is not one of these."""
    parts = path.split('/')
    if parts[:2] != ['repos', 'acme'] or len(parts) < 5 or not parts[4].isdigit():
        return None
    item, what = graph.find(parts[2], int(parts[4])), '/'.join(parts[5:])
    if item is None:
        return None
    given = json.loads(stdin or '{}')
    if parts[3] == 'issues' and (method, what) == ('POST', 'comments'):
        if item.get('locked'):
            raise Refusal(403, 'Unable to create comment because issue is locked.')
        return {'html_url': comment(graph.s, item, given['body'], now)}
    if parts[3] == 'issues' and what == 'assignees':
        return assignees(item, method, given['assignees'])
    if parts[3] != 'pulls' or item['kind'] != 'pr':
        return None
    if (method, what) == ('PATCH', ''):
        return turn(item, now, given['state'])
    if what == 'requested_reviewers':
        return reviewers(graph, now, item, method, given)
    if (method, what) == ('PUT', 'update-branch'):
        return update(item, given)
    return None


# ---- gh ----

def ready(item, undo, fail, warn):
    """`gh pr ready` as 2.108 says it."""
    name = f"Pull request acme/{item['repo']}#{item['number']}"
    if item['state'] != 'OPEN':
        fail(f'X {name} is closed. Only draft pull requests can be marked as "ready for review"')
    if item['draft'] == undo:
        return warn(f'''! {name} is already "{'in draft' if undo else 'ready for review'}"''')
    item['draft'] = undo
    warn(f'''✓ {name} is {'converted to "draft"' if undo else 'marked as "ready for review"'}''')
