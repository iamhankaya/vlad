# Design tuvali (.dc.html + canvas.json) yapısal denetimi: index uyumu, support.js/x-dc, tokens bağlantısı, bilinmeyen var(--x),
# gövdede ham hex, emoji, kapanmayan etiket, etiketsiz buton, ölü bağlantı, yükseklik uyumu, artboard çakışması.
# Kullanım: python3 -I check-canvas.py <canvas-project-dir> <tokens.css>   (çıkış 1 = sorun var)
import sys,re,os,json
from html.parser import HTMLParser
root=sys.argv[1]; tok=open(sys.argv[2]).read()
names=set(re.findall(r'(--[a-z0-9-]+)\s*:',tok))
VOID={'meta','link','br','img','input','hr'}
class P(HTMLParser):
    def __init__(s): super().__init__(convert_charrefs=True); s.st=[]; s.err=[]; s.btn=0; s.nolabel=0
    def handle_starttag(s,t,a):
        if t in VOID: return
        d=dict(a)
        if t in('button','a') : s.st.append((t,d,[False,False]))
        else: s.st.append((t,d,None))
        if t=='div' and any(x[0] in('p','span','a','button','h1','h2','h3') and x[0]!='a' for x in s.st[:-1] if x[0] in('p','span','button','h1','h2','h3')): s.err.append('div inside phrasing '+str(s.getpos()))
        if t=='p' and any(x[0] in('p','span','button','a') for x in s.st[:-1]): s.err.append('p inside phrasing/a '+str(s.getpos()))
    def handle_startendtag(s,t,a): s.err.append('self-closed '+t)
    def handle_endtag(s,t):
        if t in VOID: return
        if not s.st or s.st[-1][0]!=t: s.err.append(f'mismatch </{t}> at {s.getpos()} open={s.st[-1][0] if s.st else None}'); return
        tg,d,info=s.st.pop()
        if info and not info[0] and 'aria-label' not in d: s.err.append(f'{tg} without text or aria-label at {s.getpos()}')
    def handle_data(s,data):
        if data.strip():
            for x in s.st:
                if x[2]: x[2][0]=True
bad=0
files=sorted(f for f in os.listdir(root) if f.endswith('.dc.html'))
cj=json.load(open(os.path.join(root,'canvas.json')))
assert set(cj['boards'])==set(files)==set(cj['order']), 'index mismatch'
for f in files:
    s=open(os.path.join(root,f)).read(); e=[]
    if '<script src="./support.js"></script>' not in s: e.append('no support.js')
    if '<script type="text/x-dc" data-dc-script data-props=\'' not in s or 'class Component extends DCLogic' not in s: e.append('no dc-script')
    if not re.search(r'<link rel="stylesheet" href="ds/[^"/]+/tokens\.css">',s): e.append('no tokens link')
    if '{{' in s: e.append('hole present')
    for v in set(re.findall(r'var\((--[a-z0-9-]+)',s)):
        if v not in names: e.append('unknown var '+v)
    i=s.find('<x-dc>'); j=s.find('</x-dc>')
    if i<0 or j<0: print('FAIL',f,'no <x-dc>'); bad+=1; continue
    body=re.sub(r'<style[\s\S]*?</style>','',s[i:j])  # stil bloğundaki yer tutucu kapak renkleri serbest; işaretleme gövdesinde ham hex yasak
    hexes=set(re.findall(r'#[0-9a-fA-F]{3,8}\b',body))
    if hexes: e.append('raw hex in body '+str(hexes))
    if re.search(r'[\U0001F300-\U0001FAFF☀-➿]',s): e.append('emoji')
    if re.search(r'\s(?:style|class|href|aria-label)=[^"\']',s): e.append('unquoted attr')
    for m in re.finditer(r'href="([^"#h][^"]*)"',body):
        if m.group(1) not in files: e.append('dead link '+m.group(1))
    p=P(); p.feed(s); p.close()
    if p.st: e.append('unclosed '+str([x[0] for x in p.st]))
    e+=p.err
    mh=re.search(r'height: (\d+)px',body); h=int(mh.group(1)) if mh else -1
    if cj['boards'][f]['h']!=h or f'"height":{h}' not in s: e.append('height mismatch')
    print(('OK  ' if not e else 'FAIL'),f,len(s),h, *e[:6]); bad+=bool(e)
# overlap check
B=list(cj['boards'].items())
for i,(a,x) in enumerate(B):
    for b,y2 in B[i+1:]:
        if x['x']<y2['x']+y2['w'] and y2['x']<x['x']+x['w'] and x['y']<y2['y']+y2['h'] and y2['y']<x['y']+x['h']: print('OVERLAP',a,b); bad+=1
print('notes',[(k,v['y']) for k,v in cj.get('notes',{}).items()],'rows',sorted({v['y'] for v in cj['boards'].values()}))
sys.exit(1 if bad else 0)
