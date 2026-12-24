"""What demo-gh.py answers when somebody works on one pull request or issue:
the REST writes."""
import json


def url_of(item):
    kind = 'pull' if item['kind'] == 'pr' else 'issues'
    return f"https://github.com/acme/{item['repo']}/{kind}/{item['number']}"


# ---- REST ----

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


def rest(graph, path, method, stdin):
    """The answer, or nothing when it is not one of these."""
    parts = path.split('/')
    if parts[:2] != ['repos', 'acme'] or len(parts) < 5 or not parts[4].isdigit():
        return None
    item, what = graph.find(parts[2], int(parts[4])), '/'.join(parts[5:])
    if item is not None and parts[3] == 'issues' and what == 'assignees':
        return assignees(item, method, json.loads(stdin)['assignees'])
    return None
