"""The Norbanner Discord admins' reactions and commands.

Run every few minutes by .github/workflows/discord-reactions.yml. Only
reactions and commands from members with the Administrador role count, and
the bot adds the same reaction once it has acted, so nothing is done twice.
Reading posts and cards needs the bot's Message Content Intent.

Report forums (reportes-y-fallos, bugs-and-issues), on a post's first message:
  👀  at once: tag "In review" and a note in the thread.
  ✅  at once: opens a GitHub issue from the report and asks Claude to fix it
      (claude-fix.yml opens a pull request that waits for the next version).
  ❌  noted: the post is closed as rejected at the next `!version`.
  When the linked issue is closed as completed, the post gets "Solved".

🐛┃issues and 🔀┃pull-requests, on an issue or pull request card:
  👀  at once: label "en revisión" and a comment on GitHub.
  ✅  issue, at once: Claude fixes it. Pull request: noted (label "aprobado")
      for the next version.
  ❌  noted (label "rechazado"): closed at the next `!version`.
  🌐  the whole issue or pull request, translated to Spanish.

Commands, written in 🤖┃bot-actividad (or 🐛┃issues, 🔀┃pull-requests):
  !revision           a summary of everything waiting for a decision.
  !version [x.y.z]    closes what was rejected, then version-prepare.yml puts
                      every approved pull request (and Claude's fixes) on one
                      release branch with its CHANGELOG; once CI passes, the
                      bot posts the changes in 🤖┃bot-actividad. ✅ there publishes
                      the version (version-publish.yml), ❌ cancels it.

What the bot does (approvals, Claude starting a fix, command answers, the
version to approve) is told in 🤖┃bot-actividad, with a link to what started it.
🌐 also works in every other text channel the bot can read.

Usage:
  python scripts/discord_reactions.py [--dry-run] [--loop MINUTES]
  python scripts/discord_reactions.py report-release <info.json> <version> <prepare result> <ci result> <run url>
  python scripts/discord_reactions.py say <text>
  python scripts/discord_reactions.py claude-start|claude-done <issue> <run url>
Environment: DISCORD_BOT_TOKEN, GITHUB_TOKEN, GITHUB_REPOSITORY.
"""

import base64
import html
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone

DRY = '--dry-run' in sys.argv
TOKEN = os.environ['DISCORD_BOT_TOKEN']
GH_TOKEN = os.environ['GITHUB_TOKEN']
REPO = os.environ.get('GITHUB_REPOSITORY', 'RustamovAkrom/Norbanner')

GUILD = '1583338242122457121'
ADMIN_ROLE = '1583347740283240581'
ISSUES_CHANNEL = '1584751104485494855'    # 🐛┃issues: the issue cards
PRS_CHANNEL = '1585379415112683806'       # 🔀┃pull-requests: the pull request cards
CARD_CHANNELS = (ISSUES_CHANNEL, PRS_CHANNEL)
ACTIVITY_CHANNEL = '1585373394717905089'  # 🤖┃bot-actividad: what the bot did, for the admins
# Staff-only channels are skipped for 🌐 (the GitHub one is handled apart).
SKIP_TRANSLATE = {'1583338482267590660', '1583346910637330442'}
FORUMS = {
    '1583339005242642502': 'es',  # 🐞┃reportes-y-fallos
    '1584748862000734305': 'en',  # 🐞┃bugs-and-issues
}
TAG_NAMES = {
    'es': {'review': 'En revisión', 'approved': 'Aprobado', 'rejected': 'Rechazado', 'solved': 'Resuelto'},
    'en': {'review': 'In review', 'approved': 'Approved', 'rejected': 'Rejected', 'solved': 'Solved'},
}
TEXT = {
    'es': {
        'review': '👀 **En revisión**: el equipo está revisando este reporte. Te avisaremos aquí cuando decidamos.',
        'approved': '✅ **Aprobado**: el equipo aprobó este reporte y Claude ya está trabajando en el arreglo: {url}\n'
                    'Te avisaremos aquí cuando esté resuelto.',
        'rejected': '❌ **No se hará**: el equipo revisó este reporte y decidió no hacerlo por ahora. ¡Gracias por tomarte el tiempo de reportarlo!',
        'solved': '🎉 **¡Resuelto!** El arreglo ya está en Norbanner y llega con la nueva versión: actualiza la app cuando salga el anuncio en ✨┃novedades.',
        'translation': '🌐 **Traducción**',
    },
    'en': {
        'review': '👀 **In review**: the team is looking at this report. We will let you know here once we decide.',
        'approved': '✅ **Approved**: the team approved this report and Claude is already working on a fix: {url}\n'
                    'We will let you know here once it is solved.',
        'rejected': "❌ **Won't be done**: the team reviewed this report and decided not to do it for now. Thanks for taking the time to report it!",
        'solved': '🎉 **Solved!** The fix is now in Norbanner and ships with the new version: update the app once it is announced in ✨┃changelog.',
        'translation': '🌐 **Translation**',
    },
}
CHECK, EYES, CROSS, GLOBE, DONE = '✅', '👀', '❌', '🌐', '👌'
LABEL_REVIEW, LABEL_CLAUDE, LABEL_DISCORD = 'en revisión', 'claude', 'discord'
LABEL_APPROVED, LABEL_REJECTED = 'aprobado', 'rechazado'
RELEASE_FOOTER = re.compile(r'release (\d+\.\d+\.\d+) · ([0-9a-f]{40}) · ci=(\w+)')
VERSION = re.compile(r'^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$')
ORANGE = 14876699


# ---------------------------------------------------------------- HTTP

def request(url, method='GET', body=None, headers=None):
    data = json.dumps(body).encode() if body is not None else None
    for _ in range(5):
        req = urllib.request.Request(url, data=data, method=method, headers={
            'Content-Type': 'application/json', 'User-Agent': 'NorbannerBot (github actions, 1.0)', **(headers or {})})
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                txt = r.read()
                return json.loads(txt) if txt else {}
        except urllib.error.HTTPError as e:
            txt = e.read().decode('utf-8', 'replace')
            if e.code == 429:
                time.sleep(float(json.loads(txt).get('retry_after', 1)) + 0.3)
                continue
            raise RuntimeError(f'{e.code} {method} {url}: {txt[:300]}') from None
    raise RuntimeError(f'rate limited: {method} {url}')


def discord(method, path, body=None):
    if DRY and method != 'GET':
        print(f'    [dry-run] Discord {method} {path} {json.dumps(body, ensure_ascii=False)[:300] if body else ""}')
        return {'id': '0'}
    return request('https://discord.com/api/v10' + path, method, body, {'Authorization': 'Bot ' + TOKEN})


def github(method, path, body=None):
    if DRY and method != 'GET':
        print(f'    [dry-run] GitHub {method} {path} {json.dumps(body, ensure_ascii=False)[:200] if body else ""}')
        return {'number': 0, 'html_url': f'https://github.com/{REPO}/issues/0'}
    return request(f'https://api.github.com/repos/{REPO}' + path, method, body, {
        'Authorization': 'Bearer ' + GH_TOKEN, 'Accept': 'application/vnd.github+json'})


def github_all(path):
    out = []
    for page in range(1, 11):
        sep = '&' if '?' in path else '?'
        items = github('GET', f'{path}{sep}per_page=100&page={page}')
        out += items
        if len(items) < 100:
            break
    return out


# ---------------------------------------------------------------- translation

ES_WORDS = set('el la los las de que y en un una por con para no es se lo al del como pero más ya está son también cuando si mi '
               'me hay esto este esta qué porque muy sin sobre todo puedo quiero tengo hace'.split())
EN_WORDS = set('the and of to in is it that for on with as this be are was not but have you i my can when if from at '
               'or by an they there would should could does do what which only all'.split())


def language(text):
    words = re.findall(r"[a-záéíóúñü']+", text.lower())
    es = sum(w in ES_WORDS for w in words)
    en = sum(w in EN_WORDS for w in words)
    if es == en:
        return None
    return 'es' if es > en else 'en'


def clean(text):
    text = re.sub(r'(?s)<!--.*?-->', '', text)
    text = re.sub(r'!\[[^\]]*\]\([^)]*\)|<img[^>]*>', '[imagen]', text)
    return re.sub(r'\n{3,}', '\n\n', text).strip()


def translate(text, target):
    """Translates with MyMemory (free, no account) piece by piece; None on failure."""
    source = 'en' if target == 'es' else 'es'
    out = []
    for line in clean(text).split('\n'):
        if not line.strip() or not re.search(r'[A-Za-z]', line):
            out.append(line)
            continue
        heading = re.match(r'^\s*#{1,6}\s+(.*)$', line)
        if heading:  # translated alone, a "## Title" goes wrong: shown in bold instead
            line = heading.group(1).strip('* ')
        pieces, cur = [], ''
        for sentence in re.split(r'(?<=[.!?])\s+', line):
            if len(cur) + len(sentence) > 450 and cur:
                pieces.append(cur)
                cur = ''
            cur = (cur + ' ' + sentence).strip()
        pieces.append(cur)
        done = []
        for p in pieces:
            q = urllib.parse.urlencode({'q': p[:480], 'langpair': f'{source}|{target}'})
            try:
                d = request('https://api.mymemory.translated.net/get?' + q)
            except RuntimeError as e:
                print('    translation failed:', e)
                return None
            if d.get('responseStatus') != 200 or d.get('quotaFinished'):
                print('    translation refused:', d.get('responseDetails'))
                return None
            # Prefer the machine translation: the shared memory sometimes
            # holds unrelated phrases for short lines.
            mt = [m['translation'] for m in d.get('matches') or [] if 'MT' in str(m.get('created-by', ''))]
            done.append(html.unescape(mt[0] if mt else d['responseData']['translatedText']).strip())
        out.append(f'**{" ".join(done)}**' if heading else ' '.join(done))
    return '\n'.join(out).strip()


def spanish_title(title):
    """A short title in Spanish for the summaries; the original if it fails."""
    if language(title) == 'es':
        return title
    return (translate(title, 'es') or title).strip('* ')


# ---------------------------------------------------------------- Discord helpers

_admins = {}
_me = {}


def is_admin(user_id):
    if user_id not in _admins:
        try:
            _admins[user_id] = ADMIN_ROLE in discord('GET', f'/guilds/{GUILD}/members/{user_id}').get('roles', [])
        except RuntimeError:
            _admins[user_id] = False
    return _admins[user_id]


def bot_id():
    if 'id' not in _me:
        _me['id'] = discord('GET', '/users/@me')['id']
    return _me['id']


def pending(channel_id, message):
    """The reactions an admin added that the bot has not acted on yet."""
    found = set()
    for r in message.get('reactions') or []:
        emoji = r['emoji'].get('name')
        if emoji not in (CHECK, EYES, CROSS, GLOBE) or r.get('me'):
            continue
        users = discord('GET', f'/channels/{channel_id}/messages/{message["id"]}/reactions/'
                               f'{urllib.parse.quote(emoji)}?limit=100')
        if any(not u.get('bot') and is_admin(u['id']) for u in users):
            found.add(emoji)
    return found


def has_mark(message, emoji):
    return any(r['emoji'].get('name') == emoji and r.get('me') for r in message.get('reactions') or [])


def mark(channel_id, message_id, emoji):
    discord('PUT', f'/channels/{channel_id}/messages/{message_id}/reactions/{urllib.parse.quote(emoji)}/@me')


def say(channel_id, content, reply_to=None, embeds=None):
    body = {'content': content[:2000], 'allowed_mentions': {'parse': []}}
    if embeds:
        body['embeds'] = embeds
    if reply_to:
        body['message_reference'] = {'message_id': reply_to, 'fail_if_not_exists': False}
    return discord('POST', f'/channels/{channel_id}/messages', body)


def link(channel_id, message_id):
    return f'https://discord.com/channels/{GUILD}/{channel_id}/{message_id}'


def notify(content, source=None, embeds=None):
    """Tells the admins in 🤖┃bot-actividad; source is the (channel, message) it answers."""
    if source and source[0] == ACTIVITY_CHANNEL:
        return say(ACTIVITY_CHANNEL, content, source[1], embeds)
    if source:
        content = f'{content}\n-# ↪ {link(*source)}'
    return say(ACTIVITY_CHANNEL, content, embeds=embeds)


def reply_translation(channel_id, message_id, text, ui_lang):
    lang = language(text)
    if not lang:
        say(channel_id, f'{TEXT[ui_lang]["translation"]}: no pude saber en qué idioma está este mensaje.', message_id)
        return True
    target = 'es' if lang == 'en' else 'en'
    result = translate(text, target)
    if result is None:
        print('    translation unavailable; will retry next run')
        return False
    flag = '🇪🇸 Español' if target == 'es' else '🇬🇧 English'
    say(channel_id, f'{TEXT[ui_lang]["translation"]} · {flag}\n>>> {result[:1900]}', message_id)
    return True


def ago(iso):
    s = (datetime.now(timezone.utc) - datetime.fromisoformat(iso.replace('Z', '+00:00'))).total_seconds()
    if s < 3600:
        return f'hace {max(1, int(s // 60))} min'
    if s < 86400:
        return f'hace {int(s // 3600)} h'
    return f'hace {int(s // 86400)} d'


def snowflake_time(sid):
    ms = (int(sid) >> 22) + 1420070400000
    return datetime.fromtimestamp(ms / 1000, timezone.utc).isoformat()


# ---------------------------------------------------------------- GitHub helpers

def ensure_labels():
    have = {l['name'] for l in github('GET', '/labels?per_page=100')}
    for name, color, desc in [(LABEL_REVIEW, 'fbca04', 'El equipo lo está revisando (desde Discord)'),
                              (LABEL_CLAUDE, 'd97757', 'Claude está trabajando en el arreglo'),
                              (LABEL_DISCORD, '5865f2', 'Reporte aprobado en el Discord de Norbanner'),
                              (LABEL_APPROVED, '1a7f37', 'Aprobado en Discord para la próxima versión'),
                              (LABEL_REJECTED, 'b60205', 'Rechazado en Discord: se cierra con !version')]:
        if name not in have:
            github('POST', '/labels', {'name': name, 'color': color, 'description': desc})


def labels_of(item):
    return {l['name'] for l in item.get('labels', [])}


def set_labels(number, add=(), remove=()):
    if add:
        github('POST', f'/issues/{number}/labels', {'labels': list(add)})
    for name in remove:
        try:
            github('DELETE', f'/issues/{number}/labels/{urllib.parse.quote(name)}')
        except RuntimeError:
            pass  # it did not have it


def discord_issues():
    """Issues opened from Discord posts, by post id."""
    out = {}
    for it in github_all(f'/issues?labels={urllib.parse.quote(LABEL_DISCORD)}&state=all'):
        m = re.search(r'discord-thread:(\d+)', it.get('body') or '')
        if m:
            out[m.group(1)] = it
    return out


def ask_claude(number):
    github('POST', '/actions/workflows/claude-fix.yml/dispatches', {'ref': 'main', 'inputs': {'issue': str(number)}})


def comment(number, body):
    github('POST', f'/issues/{number}/comments', {'body': body})


def ci_state(sha):
    try:
        runs = github('GET', f'/commits/{sha}/check-runs?per_page=100').get('check_runs', [])
    except RuntimeError:
        return 'sin datos'
    if not runs:
        return 'sin ejecutar'
    if any(r['status'] != 'completed' for r in runs):
        return '⏳'
    if any(r['conclusion'] in ('failure', 'timed_out', 'cancelled', 'action_required') for r in runs):
        return '❌'
    return '✅'


def claude_pr(issue_number):
    owner = REPO.split('/')[0]
    prs = github('GET', f'/pulls?state=open&head={owner}:claude/issue-{issue_number}')
    return prs[0] if prs else None


# ---------------------------------------------------------------- forums

def forum_threads(include_archived=True):
    threads = [t for t in discord('GET', f'/guilds/{GUILD}/threads/active').get('threads', []) if t['parent_id'] in FORUMS]
    if include_archived:
        for forum in FORUMS:
            threads += discord('GET', f'/channels/{forum}/threads/archived/public?limit=50').get('threads', [])
    seen, out = set(), []
    for t in threads:
        if t['id'] not in seen and not (t.get('flags', 0) & 2):  # skip the pinned guide
            seen.add(t['id'])
            out.append(t)
    return out


_tags = {}


def forum_tags(forum_id):
    if forum_id not in _tags:
        forum = discord('GET', f'/channels/{forum_id}')
        by_name = {t['name']: t['id'] for t in forum.get('available_tags', [])}
        _tags[forum_id] = {k: by_name.get(v) for k, v in TAG_NAMES[FORUMS[forum_id]].items()}
    return _tags[forum_id]


def set_tags(thread, tag_ids, add=(), remove=()):
    tags = [t for t in thread.get('applied_tags', []) if t not in [tag_ids[r] for r in remove]]
    tags += [tag_ids[a] for a in add if tag_ids[a] and tag_ids[a] not in tags]
    tags = tags[:5]
    if tags != thread.get('applied_tags', []):
        discord('PATCH', f'/channels/{thread["id"]}', {'applied_tags': tags})
        thread['applied_tags'] = tags


def open_thread(thread):
    if thread.get('thread_metadata', {}).get('archived'):
        discord('PATCH', f'/channels/{thread["id"]}', {'archived': False})


def rejection_pending(thread, starter, tags):
    return (has_mark(starter, CROSS) and tags['rejected'] not in thread.get('applied_tags', [])
            and not thread.get('thread_metadata', {}).get('locked'))


def handle_forums(issues):
    for thread in forum_threads():
        lang = FORUMS[thread['parent_id']]
        tags = forum_tags(thread['parent_id'])
        tid = thread['id']
        issue = issues.get(tid)

        # Solved: the linked issue was closed as completed.
        if issue and issue['state'] == 'closed' and issue.get('state_reason') == 'completed' \
                and tags['solved'] and tags['solved'] not in thread.get('applied_tags', []):
            print(f'  post {tid}: solved by #{issue["number"]}')
            open_thread(thread)
            set_tags(thread, tags, add=['solved'], remove=['review', 'approved'])
            say(tid, TEXT[lang]['solved'])

        try:
            starter = discord('GET', f'/channels/{tid}/messages/{tid}')
        except RuntimeError:
            continue  # the first message was deleted
        todo = pending(tid, starter)
        if not todo:
            continue
        print(f'  post {tid} "{thread["name"]}": {" ".join(sorted(todo))}')
        text = starter.get('content') or ''
        files = [a['url'] for a in starter.get('attachments', [])]

        if GLOBE in todo:
            if text and reply_translation(tid, tid, f'{thread["name"]}\n\n{text}', lang):
                mark(tid, tid, GLOBE)
        if CHECK in todo and CROSS in todo:
            print('    both ✅ and ❌: waiting for the admin to remove one')
            continue
        if EYES in todo:
            open_thread(thread)
            set_tags(thread, tags, add=['review'])
            say(tid, TEXT[lang]['review'])
            mark(tid, tid, EYES)
        if CHECK in todo:
            if not text and not files:
                print('    empty first message: is the Message Content Intent on? skipping')
                continue
            if not issue:
                body = clean(text) + ''.join(f'\n\n![adjunto]({u})' for u in files)
                body += (f'\n\n---\nReported on Discord by **{starter["author"]["username"]}** · '
                         f'[open the post](https://discord.com/channels/{GUILD}/{tid})\n<!-- discord-thread:{tid} -->')
                issue = github('POST', '/issues', {'title': thread['name'][:250], 'body': body,
                                                   'labels': [LABEL_DISCORD, LABEL_CLAUDE]})
                issues[tid] = issue
            else:
                if issue['state'] == 'closed':
                    github('PATCH', f'/issues/{issue["number"]}', {'state': 'open'})
                set_labels(issue['number'], add=[LABEL_CLAUDE], remove=[LABEL_REJECTED])
            ask_claude(issue['number'])
            open_thread(thread)
            set_tags(thread, tags, add=['approved'], remove=['review', 'rejected'])
            say(tid, TEXT[lang]['approved'].format(url=issue['html_url']))
            notify(f'📥 **Reporte aprobado en Discord** → issue #{issue["number"]}: {issue["html_url"]}\n'
                   f'🤖 Claude está trabajando en el arreglo; su PR entrará en la próxima `!version`. '
                   f'Post: https://discord.com/channels/{GUILD}/{tid}')
            mark(tid, tid, CHECK)
        if CROSS in todo:
            if issue and issue['state'] == 'open':
                set_labels(issue['number'], add=[LABEL_REJECTED], remove=[LABEL_CLAUDE])
            notify(f'📝 Reporte del foro anotado como **rechazado**: «{thread["name"]}». '
                   f'Se cierra con la próxima `!version`. https://discord.com/channels/{GUILD}/{tid}')
            mark(tid, tid, CROSS)


def close_rejected_posts(issues):
    closed = []
    for thread in forum_threads():
        tags = forum_tags(thread['parent_id'])
        try:
            starter = discord('GET', f'/channels/{thread["id"]}/messages/{thread["id"]}')
        except RuntimeError:
            continue
        if not rejection_pending(thread, starter, tags):
            continue
        lang = FORUMS[thread['parent_id']]
        issue = issues.get(thread['id'])
        if issue and issue['state'] == 'open':
            github('PATCH', f'/issues/{issue["number"]}', {'state': 'closed', 'state_reason': 'not_planned'})
        open_thread(thread)
        set_tags(thread, tags, add=['rejected'], remove=['review', 'approved'])
        say(thread['id'], TEXT[lang]['rejected'])
        discord('PATCH', f'/channels/{thread["id"]}', {'archived': True, 'locked': True})
        closed.append(f'🐞 «{thread["name"]}»')
    return closed


# ---------------------------------------------------------------- GitHub channel

CARD_URL = re.compile(rf'https://github\.com/{re.escape(REPO)}/(issues|pull)/(\d+)')


def translate_item(channel, reply_to, is_pr, number):
    """🌐 on a card: the whole issue or pull request, from GitHub, in Spanish."""
    item = github('GET', f'/pulls/{number}' if is_pr else f'/issues/{number}')
    name = f'{"PR" if is_pr else "Issue"} #{number}'
    text = f'# {item["title"]}\n\n{clean(item.get("body") or "")}'
    if language(text) == 'es':
        say(channel, f'🌐 El {name} ya está escrito en español.', reply_to)
        return True
    if len(text) > 3500:  # the free translator allows a limited amount a day
        text = text[:3500].rsplit('\n', 1)[0] + '\n…'
        cut = f'\n-# Traduje el principio; el resto está en {item["html_url"]}'
    else:
        cut = ''
    result = translate(text, 'es')
    if result is None:
        return False
    chunks, cur = [], f'🌐 **Traducción del {name}** · 🇪🇸 Español\n'
    for para in (result + cut).split('\n'):
        if len(cur) + len(para) > 1900:
            chunks.append(cur)
            cur = ''
        cur += para[:1900] + '\n'
    chunks.append(cur)
    for i, chunk in enumerate(chunks[:5]):
        say(channel, chunk, reply_to if i == 0 else None)
    return True


def handle_card(channel, msg, url, todo):
    if GLOBE in todo:
        kind, number = CARD_URL.match(url).groups()
        if translate_item(channel, msg['id'], kind == 'pull', number):
            mark(channel, msg['id'], GLOBE)
    todo = todo - {GLOBE}
    if not todo:
        return
    kind, number = CARD_URL.match(url).groups()
    is_pr = kind == 'pull'
    name = f'{"PR" if is_pr else "Issue"} #{number}'
    print(f'  card {msg["id"]} {name}: {" ".join(sorted(todo))}')
    if CHECK in todo and CROSS in todo:
        print('    both ✅ and ❌: waiting for the admin to remove one')
        return
    item = github('GET', f'/pulls/{number}' if is_pr else f'/issues/{number}')
    if item.get('state') != 'open':
        notify(f'ℹ️ {name} ya no está abierto en GitHub: no hice nada.', (channel, msg['id']))
        for e in todo:
            mark(channel, msg['id'], e)
        return
    labels = labels_of(item)
    if EYES in todo:
        set_labels(number, add=[LABEL_REVIEW])
        comment(number, '👀 The team is reviewing this. / El equipo lo está revisando.')
        notify(f'👀 {name} marcado **en revisión** en GitHub.', (channel, msg['id']))
        mark(channel, msg['id'], EYES)
    if CHECK in todo and is_pr:
        set_labels(number, add=[LABEL_APPROVED], remove=[LABEL_REJECTED, LABEL_REVIEW])
        notify(f'📝 {name} **aprobado** para la próxima versión. Entra cuando escribas `!version`.', (channel, msg['id']))
        mark(channel, msg['id'], CHECK)
    elif CHECK in todo:
        if LABEL_CLAUDE not in labels:
            set_labels(number, add=[LABEL_CLAUDE], remove=[LABEL_REJECTED, LABEL_REVIEW])
            ask_claude(number)
            notify(f'🤖 {name} aprobado: se lo pasé a Claude. Aquí te aviso cuando empiece y qué cambió cuando termine.', (channel, msg['id']))
        else:
            notify(f'🤖 Claude ya estaba trabajando en el {name}.', (channel, msg['id']))
        mark(channel, msg['id'], CHECK)
    if CROSS in todo:
        set_labels(number, add=[LABEL_REJECTED], remove=[LABEL_APPROVED, LABEL_REVIEW])
        notify(f'📝 {name} anotado como **rechazado**. Se cierra con la próxima `!version`.', (channel, msg['id']))
        mark(channel, msg['id'], CROSS)


def handle_release_message(channel, msg, todo):
    """✅ or ❌ on the message that version-prepare.yml left for the admins."""
    footer = ((msg.get('embeds') or [{}])[0].get('footer') or {}).get('text', '')
    m = RELEASE_FOOTER.search(footer)
    if not m or not (todo & {CHECK, CROSS}):
        return
    version, sha, ci = m.groups()
    print(f'  release {version}: {" ".join(sorted(todo))}')
    if CHECK in todo and CROSS in todo:
        return
    if CROSS in todo:
        say(channel, f'🛑 Versión {version} **cancelada**: no se publica nada. Lo aprobado sigue anotado para la próxima `!version`.', msg['id'])
        mark(channel, msg['id'], CROSS)
        return
    if ci != 'success':
        say(channel, f'⚠️ La versión {version} no se puede publicar porque el CI no pasó. Escribe `!version` de nuevo cuando esté arreglado.', msg['id'])
    else:
        github('POST', '/actions/workflows/version-publish.yml/dispatches',
               {'ref': 'main', 'inputs': {'version': version, 'sha': sha}})
        say(channel, f'🚀 **Publicando la versión {version}**. Fusiono los cambios en main y arranca la compilación: '
                     f'el anuncio sale en ✨┃changelog y ✨┃novedades en unos 15-20 minutos.', msg['id'])
    mark(channel, msg['id'], CHECK)


def handle_github_channel(issues):
    """Commands (in either admin channel), card reactions and the version to approve."""
    me = bot_id()
    for channel in (ISSUES_CHANNEL, PRS_CHANNEL, ACTIVITY_CHANNEL):
        for msg in reversed(discord('GET', f'/channels/{channel}/messages?limit=100')):
            content = (msg.get('content') or '').strip()
            # Commands from admins, oldest first.
            if content.lower().startswith(('!revision', '!revisión', '!version', '!versión')) and not msg['author'].get('bot'):
                if has_mark(msg, DONE) or not is_admin(msg['author']['id']):
                    continue
                print(f'  command {content!r}')
                source = (channel, msg['id'])
                if content.split()[0].lower() in ('!revision', '!revisión'):
                    command_revision(source, issues)
                else:
                    command_version(source, content.split()[1:], issues)
                mark(channel, msg['id'], DONE)
                continue
            if not msg.get('reactions'):
                continue
            todo = pending(channel, msg)
            if not todo:
                continue
            if msg['author']['id'] == me and RELEASE_FOOTER.search(
                    ((msg.get('embeds') or [{}])[0].get('footer') or {}).get('text', '')):
                handle_release_message(channel, msg, todo)
                continue
            url = next((e.get('url') for e in msg.get('embeds', []) if e.get('url') and CARD_URL.match(e['url'])), None)
            if url and channel in CARD_CHANNELS:
                handle_card(channel, msg, url, todo)
            elif GLOBE in todo:
                e = (msg.get('embeds') or [{}])[0]
                text = '\n\n'.join(x for x in [e.get('title', ''), e.get('description', ''), msg.get('content', '')] if x)
                if text and reply_translation(channel, msg['id'], text, 'es'):
                    mark(channel, msg['id'], GLOBE)


# ---------------------------------------------------------------- commands

def open_items():
    items = github_all('/issues?state=open')
    issues = [i for i in items if 'pull_request' not in i]
    prs = [i for i in items if 'pull_request' in i]
    return issues, prs


def approved_prs(prs):
    """Pull requests that go into the next version: approved ones and Claude's fixes."""
    out = []
    for p in prs:
        labels = labels_of(p)
        if LABEL_REJECTED in labels or p.get('draft'):
            continue
        if LABEL_APPROVED in labels or LABEL_CLAUDE in labels:
            out.append(p)
    return out


def lines(items, limit=10, size=1050):
    """A list for one embed; Discord allows about 6000 characters per message."""
    shown, total = [], 0
    for item in items[:limit]:
        if total + len(item) > size:
            break
        shown.append(item)
        total += len(item) + 1
    extra = len(items) - len(shown)
    return '\n'.join(shown) + (f'\n… y {extra} más' if extra > 0 else '')


def command_revision(source, issues_by_thread):
    issues, prs = open_items()
    embeds = []

    # Forum posts without a decision.
    posts = []
    for t in sorted(forum_threads(include_archived=False), key=lambda t: t['id'], reverse=True):
        tags = forum_tags(t['parent_id'])
        applied = set(t.get('applied_tags', []))
        if applied & {tags['approved'], tags['rejected'], tags['solved']} or t.get('thread_metadata', {}).get('locked'):
            continue
        try:
            starter = discord('GET', f'/channels/{t["id"]}/messages/{t["id"]}')
        except RuntimeError:
            continue
        if has_mark(starter, CROSS) or has_mark(starter, CHECK):
            continue
        flag = '🇪🇸' if FORUMS[t['parent_id']] == 'es' else '🇬🇧'
        review = '👀 ' if tags['review'] in applied else ''
        title = t['name'] if flag == '🇪🇸' else f'{t["name"]} → «{spanish_title(t["name"])}»' if len(posts) < 10 else t['name']
        likes = sum(r.get('count', 0) for r in starter.get('reactions') or [] if r['emoji'].get('name') == '👍')
        posts.append(f'• {flag} {review}[{title[:120]}](https://discord.com/channels/{GUILD}/{t["id"]})'
                     f' · {ago(snowflake_time(t["id"]))}' + (f' · 👍 {likes}' if likes else ''))
    embeds.append({'title': f'🐞 Reportes del foro sin decidir ({len(posts)})', 'color': 0x5865F2,
                   'description': lines(posts) or 'Nada pendiente.'})

    # Issues without a decision.
    rows = []
    for i in issues:
        labels = labels_of(i)
        if labels & {LABEL_CLAUDE, LABEL_REJECTED}:
            continue
        review = '👀 ' if LABEL_REVIEW in labels else ''
        title = spanish_title(i['title']) if len(rows) < 10 else i['title']
        rows.append(f'• {review}[#{i["number"]} {title[:120]}]({i["html_url"]}) · {ago(i["created_at"])}')
    embeds.append({'title': f'🐛 Issues abiertos sin decidir ({len(rows)})', 'color': 0x2DA44E,
                   'description': lines(rows) or 'Nada pendiente.'})

    # Pull requests without a decision.
    rows = []
    for p in prs:
        labels = labels_of(p)
        if labels & {LABEL_APPROVED, LABEL_REJECTED, LABEL_CLAUDE}:
            continue
        review = '👀 ' if LABEL_REVIEW in labels else ''
        if len(rows) < 10:
            full = github('GET', f'/pulls/{p["number"]}')
            extra = f' · +{full["additions"]}/−{full["deletions"]} · CI {ci_state(full["head"]["sha"])}'
            title = spanish_title(p['title'])
        else:
            extra, title = '', p['title']
        rows.append(f'• {review}[#{p["number"]} {title[:110]}]({p["html_url"]}){extra}')
    embeds.append({'title': f'🔀 Pull requests sin decidir ({len(rows)})', 'color': 0x0969DA,
                   'description': lines(rows) or 'Nada pendiente.'})

    # Claude's work.
    rows = []
    for i in issues:
        if LABEL_CLAUDE not in labels_of(i) or LABEL_REJECTED in labels_of(i):
            continue
        pr = claude_pr(i['number'])
        state = (f'PR [#{pr["number"]}]({pr["html_url"]}) listo · CI {ci_state(pr["head"]["sha"])}' if pr
                 else 'trabajando… (o no pudo: mira el issue)')
        rows.append(f'• [#{i["number"]} {spanish_title(i["title"])[:90]}]({i["html_url"]}) → {state}')
    embeds.append({'title': f'🤖 Claude ({len(rows)})', 'color': 0xD97757,
                   'description': lines(rows) or 'Claude no tiene nada en curso.'})

    # What the next `!version` would do.
    approved = approved_prs(prs)
    rejected = [x for x in issues + prs if LABEL_REJECTED in labels_of(x)]
    rejected_posts = 0
    for t in forum_threads():
        try:
            starter = discord('GET', f'/channels/{t["id"]}/messages/{t["id"]}')
        except RuntimeError:
            continue
        if rejection_pending(t, starter, forum_tags(t['parent_id'])):
            rejected_posts += 1
    rows = [f'• ✅ [#{p["number"]} {p["title"][:100]}]({p["html_url"]})' for p in approved]
    desc = (lines(rows) or 'Ningún cambio aprobado todavía.') + \
        f'\n\n❌ Se cerrarán: {len(rejected)} en GitHub y {rejected_posts} reportes del foro.' + \
        f'\n\nEscribe `!version` para preparar la versión {next_version()}.'
    embeds.append({'title': '📦 Próxima versión', 'color': ORANGE, 'description': desc[:4000]})

    notify('📋 **Pendiente de revisar**', source, embeds=embeds)


def current_version():
    raw = github('GET', '/contents/Cargo.toml?ref=main')
    text = base64.b64decode(raw['content']).decode('utf-8')
    return re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', text, re.M | re.S).group(1)


def next_version():
    try:
        major, minor, patch = map(int, current_version().split('.'))
        return f'{major}.{minor}.{patch + 1}'
    except Exception:
        return '(la siguiente)'


def command_version(source, args, issues_by_thread):
    version = args[0].lstrip('v') if args else next_version()
    if not VERSION.match(version):
        notify(f'⚠️ «{version}» no es un número de versión válido. Escribe `!version` o, por ejemplo, `!version 0.3.0`.', source)
        return
    current = current_version()
    if tuple(map(int, version.split('.'))) <= tuple(map(int, current.split('.'))):
        notify(f'⚠️ La versión {version} no es mayor que la actual ({current}).', source)
        return

    # 1. What was rejected is closed now.
    issues, prs = open_items()
    closed = []
    for item in issues + prs:
        if LABEL_REJECTED not in labels_of(item):
            continue
        is_pr = 'pull_request' in item
        comment(item['number'], "❌ The team decided not to go ahead with this. Thanks! / El equipo decidió no seguir con esto. ¡Gracias!")
        body = {'state': 'closed'} if is_pr else {'state': 'closed', 'state_reason': 'not_planned'}
        github('PATCH', f'/pulls/{item["number"]}' if is_pr else f'/issues/{item["number"]}', body)
        closed.append(f'{"🔀 PR" if is_pr else "🐛 Issue"} #{item["number"]} {item["title"][:80]}')
    closed += close_rejected_posts(issues_by_thread)

    # 2. What was approved goes on one release branch.
    approved = approved_prs([p for p in prs if LABEL_REJECTED not in labels_of(p)])
    waiting = [i for i in issues if LABEL_CLAUDE in labels_of(i) and not claude_pr(i['number'])]
    text = ''
    if closed:
        text += f'❌ **Cerré {len(closed)} rechazados:**\n' + lines([f'• {c}' for c in closed], 15) + '\n\n'
    if not approved:
        notify(text + '📦 No hay cambios aprobados: no preparo ninguna versión.', source)
        return
    github('POST', '/actions/workflows/version-prepare.yml/dispatches', {'ref': 'main', 'inputs': {'version': version}})
    text += (f'🛠️ **Preparando la versión {version}** con {len(approved)} cambios:\n'
             + lines([f'• #{p["number"]} {p["title"][:100]}' for p in approved], 15))
    if waiting:
        text += '\n\n⏳ Claude todavía trabaja en ' + ', '.join(f'#{i["number"]}' for i in waiting) + ': quedan para la siguiente.'
    text += ('\n\nClaude escribe el CHANGELOG y el CI comprueba todo. Cuando esté lista te dejo aquí los cambios '
             'para que la apruebes con ✅ (suele tardar 20-40 minutos).')
    notify(text, source)


# ---------------------------------------------------------------- 🌐 everywhere else

def handle_translations():
    skip = SKIP_TRANSLATE | set(CARD_CHANNELS) | {ACTIVITY_CHANNEL}
    for ch in discord('GET', f'/guilds/{GUILD}/channels'):
        if ch['type'] not in (0, 5) or ch['id'] in skip:
            continue
        try:
            messages = discord('GET', f'/channels/{ch["id"]}/messages?limit=50')
        except RuntimeError:
            continue  # the bot cannot read this channel
        for msg in messages:
            if not any(r['emoji'].get('name') == GLOBE and not r.get('me') for r in msg.get('reactions') or []):
                continue
            if GLOBE not in pending(ch['id'], msg):
                continue
            text = msg.get('content') or '\n\n'.join(
                x for e in msg.get('embeds', []) for x in [e.get('title', ''), e.get('description', '')] if x)
            print(f'  🌐 message {msg["id"]} in #{ch["name"]}')
            if text and reply_translation(ch['id'], msg['id'], text, 'es'):
                mark(ch['id'], msg['id'], GLOBE)


# ---------------------------------------------------------------- called by claude-fix.yml

def spanish_section(body):
    """The "## Resumen en español" part that Claude adds to its pull requests."""
    m = re.search(r'(?ims)^#{1,3}\s*resumen en espa[ñn]ol\s*$(.*?)(?=^#{1,3}\s|\Z)', body or '')
    return m.group(1).strip() if m else ''


def claude_start(number, run_url):
    issue = github('GET', f'/issues/{number}')
    say(ACTIVITY_CHANNEL, f'🛠️ **Claude empezó a trabajar en el issue #{number}**: «{spanish_title(issue["title"])[:150]}»\n'
                          f'Míralo trabajar en vivo: {run_url}\n-# Cuando termine te digo aquí qué cambió.')


def claude_done(number, run_url):
    issue = github('GET', f'/issues/{number}')
    title = spanish_title(issue['title'])[:150]
    pr = claude_pr(number)
    if not pr:
        # Claude explains on the issue why it did not change anything.
        notes = [c for c in github('GET', f'/issues/{number}/comments?per_page=100')
                 if c['user']['type'] == 'Bot' and 'claude' in c['user']['login'].lower()]
        why = clean(notes[-1]['body']) if notes else ''
        if why and language(why) == 'en':
            why = translate(why[:1500], 'es') or why
        embed = {'title': f'⚠️ Claude no hizo cambios en el issue #{number}', 'url': issue['html_url'], 'color': 0xBF8700,
                 'description': (f'«{title}»\n\n' + (f'**Lo que explicó:**\n{why[:2500]}' if why else
                                 'No dejó explicación: revisa la ejecución.') + f'\n\n🔍 Ejecución: {run_url}')[:4000],
                 'footer': {'text': 'El issue sigue abierto: puedes aclararlo en GitHub y volver a reaccionar ✅'}}
        say(ACTIVITY_CHANNEL, '', embeds=[embed])
        return
    full = github('GET', f'/pulls/{pr["number"]}')
    files = github('GET', f'/pulls/{pr["number"]}/files?per_page=100')
    summary = spanish_section(full.get('body'))
    if not summary:
        body = re.sub(r'(?i)^\s*(fixes|closes|resolves) #\d+\.?\s*', '', clean(full.get('body') or '')).strip()
        body = re.sub(r'(?s)```.*?```', '', body)
        body = re.split(r'(?im)^#{1,3}\s*(how i tested|testing|cómo lo probé|pruebas)\b', body)[0].strip()[:1200]
        summary = (translate(body[:1800], 'es') if language(body) == 'en' else body) or body
    rows = [f'`{f["filename"]}` +{f["additions"]}/−{f["deletions"]}' for f in files]
    embed = {'title': f'✅ Claude terminó el issue #{number}', 'url': full['html_url'], 'color': 0x2DA44E,
             'description': (f'«{title}»\n\n**Qué cambió:**\n{summary[:2400]}').strip()[:4000],
             'fields': [{'name': f'📁 Archivos ({len(files)}) · +{full["additions"]}/−{full["deletions"]}',
                         'value': lines(rows, 12, 950) or '—'},
                        {'name': '🔗 Dónde verlo',
                         'value': f'[Pull request #{full["number"]}]({full["html_url"]}) · '
                                  f'[ver los cambios línea por línea]({full["html_url"]}/files) · [ejecución]({run_url})'}],
             'footer': {'text': 'Entra solo en la próxima !version · ❌ en su tarjeta de 🔀┃pull-requests para descartarlo'}}
    say(ACTIVITY_CHANNEL, '', embeds=[embed])


# ---------------------------------------------------------------- called by the version workflows

def report_release(info_path, version, prepare_result, ci_result, run_url):
    """Leaves the prepared version in 🤖┃bot-actividad for the admins to approve."""
    try:
        info = json.load(open(info_path, encoding='utf-8'))
    except (OSError, ValueError):
        info = {}
    sha = info.get('sha', '')
    included = info.get('included', [])
    skipped = info.get('skipped', [])
    summary = (info.get('summary') or '').strip()
    if prepare_result != 'success' or not sha:
        say(ACTIVITY_CHANNEL, f'⚠️ **No pude preparar la versión {version}.** No se publicó nada y lo aprobado sigue anotado. '
                              f'Mira qué pasó: {run_url}')
        return
    ok = ci_result == 'success'
    desc = (summary[:2600] + '\n\n') if summary else ''
    desc += '**Incluye:** ' + ', '.join(f'[#{p["number"]}]({p["url"]})' for p in included)
    if skipped:
        desc += '\n\n⚠️ **Quedaron fuera** (chocan con otros cambios):\n' + \
            '\n'.join(f'• [#{p["number"]}]({p["url"]}) {p["title"][:80]}' for p in skipped)
    branch = f'https://github.com/{REPO}/compare/main...release/{version}'
    desc += f'\n\n🔍 Todos los cambios juntos: {branch}\n🧪 CI: ' + ('✅ pasó' if ok else f'❌ falló · {run_url}')
    desc += ('\n\n**Reacciona ✅ para publicarla o ❌ para cancelarla.**' if ok
             else '\n\nNo se puede publicar así. Lo aprobado sigue anotado: arréglalo y escribe `!version` otra vez.')
    embed = {'title': f'📦 Versión {version} lista para publicar' if ok else f'⚠️ Versión {version}: el CI falló',
             'description': desc[:4000], 'color': 0x2DA44E if ok else 0xCF222E,
             'footer': {'text': f'release {version} · {sha} · ci={ci_result}'}}
    say(ACTIVITY_CHANNEL, '', embeds=[embed])


def run_once(issues):
    failed = False
    for step, args in ((handle_forums, (issues,)), (handle_github_channel, (issues,)), (handle_translations, ())):
        print(step.__name__)
        try:
            step(*args)
        except Exception as e:  # one broken part should not stop the others
            failed = True
            print(f'  ERROR in {step.__name__}: {type(e).__name__}: {e}')
    return failed


def code_changed():
    """True when main has a newer discord_reactions.py than the one running."""
    running = os.environ.get('GITHUB_SHA')
    if not running:
        return False
    try:
        latest = github('GET', '/commits?sha=main&path=scripts/discord_reactions.py&per_page=1')[0]['sha']
        return github('GET', f'/compare/{latest}...{running}')['status'] not in ('identical', 'ahead')
    except (RuntimeError, IndexError, KeyError):
        return False


def main():
    if len(sys.argv) > 1 and sys.argv[1] == 'report-release':
        report_release(*sys.argv[2:7])
        return
    if len(sys.argv) > 1 and sys.argv[1] in ('claude-start', 'claude-done'):
        (claude_start if sys.argv[1] == 'claude-start' else claude_done)(sys.argv[2], sys.argv[3])
        return
    if len(sys.argv) > 1 and sys.argv[1] == 'say':
        say(ACTIVITY_CHANNEL, ' '.join(sys.argv[2:]))
        return
    ensure_labels()
    if '--loop' not in sys.argv:
        sys.exit(1 if run_once(discord_issues()) else 0)
    # --loop MINUTES: look every minute until then (GitHub starts scheduled
    # runs hours late, so the workflow keeps one of these going instead).
    minutes = float(sys.argv[sys.argv.index('--loop') + 1])
    end = time.time() + minutes * 60
    rounds = 0
    while time.time() < end:
        started = time.time()
        print(f'--- {datetime.now(timezone.utc):%H:%M:%S}')
        try:
            run_once(discord_issues())
        except Exception as e:
            print(f'  ERROR: {type(e).__name__}: {e}')
        _admins.clear()  # roles may change
        rounds += 1
        if rounds % 10 == 0 and code_changed():
            print('A newer version of this script is on main: stopping so the next run uses it.')
            break
        time.sleep(max(5, 60 - (time.time() - started)))


if __name__ == '__main__':
    main()
