import re, html, sys
src = open(sys.argv[1]).read()
# parse commands in order with groups
groups=[]; cur=None
for line in src.splitlines():
    m=re.match(r'^## (.+)',line)
    if m:
        cur=m.group(1); continue
    m=re.match(r'^\| `(:[^`]+)` \| (?:`([^`]+)`|—) \| (.+?) \| (yes|no) \|',line)
    if m and cur and cur!='How to read the tables':
        if not groups or groups[-1][0]!=cur: groups.append((cur,[]))
        groups[-1][1].append((m.group(1), m.group(2) or '—', m.group(3)))
ALL=[c for g in groups for c in g[1]]
assert len(ALL)==128, len(ALL)
GROUP_LABEL={'Navigation and Help':'navigation and help','Dashboard and the screens not yet built':'dashboard and screens'}
def split_sig(sig):
    i=sig.find(' [')
    return (sig,'') if i<0 else (sig[:i], sig[i:])

class Grid:
    def __init__(s,w,h): s.w,s.h=w,h; s.c=[[(' ','') for _ in range(w)] for _ in range(h)]
    def put(s,x,y,text,cls=''):
        for i,ch in enumerate(text):
            if 0<=x+i<s.w and 0<=y<s.h: s.c[y][x+i]=(ch,cls)
    def fill(s,x,y,w,ch,cls=''): s.put(x,y,ch*w,cls)
    def html(s):
        out=[]
        for row in s.c:
            line=''; run=''; rc=None
            for ch,cl in row:
                if cl!=rc:
                    if run: line+=f'<span class="{rc}">{html.escape(run)}</span>' if rc else html.escape(run)
                    run=''; rc=cl
                run+=ch
            if run: line+=f'<span class="{rc}">{html.escape(run)}</span>' if rc else html.escape(run)
            out.append(line)
        return '\n'.join(out)

def clip(t,n):
    return t if len(t)<=n else (t[:n-1]+'…' if n>0 else '')

DASH=["NET POSITION                     30 DAYS",
"$ 245 824.10                     + 1 268","",
"NET WORTH · 18 MONTHS                                          INCOME VS EXPENSE · 6M",
"▁▂▂▃▃▃▄▅▄▅▅▆▆▆▇▇▇█                                             jul  ██████   ███████",
"                                                               aug  ████████ ███████",
"                                                               sep  ████     ██████","",
"WHERE IT WENT · 30D                 BUDGETS THIS PERIOD                       day 21/30",
"housing    31%                      groceries  ████████████████░░░░░   918 / 1 200",
"groceries  18%                      dining     █████████████████████   412 / 300",
"transport  17%                      transport  ██████████░░░░░░░░░░░   190 / 400","",
"ACCOUNTS                                                                       balance",
"Everyday                                                                     4 210.55",
"Bills                                                                        1 806.00",
"Offset                                                                      38 400.00",
"Visa                                                                        -1 223.40",
"Super                                                                      186 300.00",
"Brokerage                                                                   16 330.95","",
"BILLS DUE                                                                            ",
"Electricity            in 4 days                                              212.00",
"Internet               in 9 days                                               89.00",
"Car insurance          in 12 days                                             640.00",
"Council rates          in 21 days                                             512.00"]

def frame(w,h):
    g=Grid(w,h)
    g.fill(0,0,w,' ','tb'); g.put(1,0,'Personal Ledger','tb xb'); r='COMMAND  ·  ✓ Synced 14:02'; g.put(w-len(r)-1,0,r,'tb')
    for i,l in enumerate(DASH[:h-3]): g.put(2,i+2,l[:w-4],'dim')
    g.fill(0,h-1,w,' ','hb'); g.put(1,h-1,'esc','hk'); g.put(5,h-1,'close command window','hb'); g.put(w-8,h-1,'COMMAND','hb')
    return g

KEYS=[('up/down','select'),('tab','complete'),('enter','run'),('ctrl+r','history'),('esc','close')]

def rows_for(state):
    if state=='rest':
        rows=[('H','recent'),('E',(':budgets set-amount dining 300','','e',"set a Category's Budget Amount for the month, the selected one by default",None)),
              ('E',(':transactions import','','i',"bring a bank statement's lines in as Transactions",None)),
              ('E',(':settings display','','—','date format, row density, glyphs and colours',None))]
        for gname,cmds in groups:
            rows.append(('H',GROUP_LABEL.get(gname,gname.lower())))
            for s,k,d in cmds:
                n,p=split_sig(s); rows.append(('E',(n,p,k,d,None)))
        return rows,1,'',128,46,6
    else:
        cmds=[c for c in ALL if c[0].startswith(':budgets')]
        rows=[]
        for s,k,d in cmds:
            n,p=split_sig(s); rows.append(('E',(n,p,k,d,(1,4))))
        sel=[i for i,r in enumerate(rows) if r[1][0]==':budgets set-amount'][0]
        return rows,sel,'bud',len(cmds),max(len(c[0]) for c in cmds),max(len(c[1]) for c in cmds)

def draw(variant,w,h,state):
    g=frame(w,h)
    W,margin,anchor,bar=variant['W'],variant['margin'],variant['anchor'],variant['bar']
    width=min(W,w-2*margin)
    x=(w-width)//2
    if anchor=='sixth':
        y=max(h//6,1); maxh=max(h-y-2,1)
    else:
        y=2; maxh=h-4
    chrome=5+(2 if bar else 0)
    cap=max(maxh-2-chrome,1)
    rows,sel,typed,count,widest,keyw=rows_for(state)
    top=max(0,sel-cap+1) if sel>=cap else 0
    vis=rows[top:top+cap]; more=sum(1 for k,_ in rows[top+len(vis):] if k=='E')
    total_lines=len(rows); overflow=total_lines>cap
    body=len(vis)
    height=(2+chrome-1+(1 if more else 0)+body)
    if anchor=='fixed': height=maxh
    height=min(height,maxh)
    inner=width-2
    # clear + border
    for yy in range(y,y+height): g.fill(x,yy,width,' ','pal')
    g.put(x,y,'┌'+'─'*inner+'┐','pal'); g.put(x,y+height-1,'└'+'─'*inner+'┘','pal')
    for yy in range(y+1,y+height-1): g.put(x,yy,'│','pal'); g.put(x+width-1,yy,'│','pal')
    ix=x+1; iy=y+1
    cnt=f'{count} of 128'
    g.put(ix,iy,':'+typed,'pal xb'); g.put(ix+1+len(typed),iy,'▌','pal xacc'); g.put(ix+inner-len(cnt),iy,cnt,'pal xmut')
    g.put(ix,iy+1,'─'*inner,'pal')
    rw=inner-(1 if overflow else 0)
    namec=min(widest,rw//2); gap=2
    selected_cut=False; sel_desc=''; sel_sig=''
    for i,(kind,r) in enumerate(vis):
        yy=iy+2+i
        if kind=='H':
            g.put(ix,yy,r.upper(),'pal xmut xb'); continue
        n,p,k,d,m=r; selrow=(top+i==sel)
        base='xsel' if selrow else 'pal'
        full=n+p; cut=len(full)>namec; shown=clip(full,namec)
        g.fill(ix,yy,rw,' ',base)
        nn=shown[:len(n)]; pp=shown[len(n):]
        if m: 
            g.put(ix,yy,nn,base); g.put(ix+m[0],yy,nn[m[0]:m[1]],base+' xacc xb')
        else: g.put(ix,yy,nn,base)
        g.put(ix+len(nn),yy,pp,base+' xmut')
        g.put(ix+namec+gap,yy,k,base)
        room=rw-(namec+gap+keyw+gap)
        g.put(ix+namec+gap+keyw+gap,yy,clip(d,room),base)
        if selrow: selected_cut=cut; sel_desc=d; sel_sig=full
    ry=iy+2+body
    if more: g.put(ix,ry,f'… {more} more below','pal xmut'); ry+=1
    if overflow:
        # thumb
        frac=cap/total_lines; tl=max(1,round(body*frac)); tp=round((body-tl)*(top/max(1,total_lines-cap)))
        for t in range(tl): g.put(ix+inner-1,iy+2+tp+t,'▐','pal xmut')
    if anchor=='fixed':
        ry=y+height-1-(4 if bar else 2)
    g.put(ix,ry,'─'*inner,'pal'); ry+=1
    if bar:
        g.fill(ix,ry,inner,' ','xdesc'); g.put(ix,ry,' '+clip(sel_desc,inner-1),'xdesc xbar'); ry+=1
        g.put(ix,ry,'─'*inner,'pal'); ry+=1
    g.fill(ix,ry,inner,' ','xstat'); cx=ix+1
    if selected_cut:
        g.put(cx,ry,clip(sel_sig,inner-1),'xstat'); cx+=len(sel_sig)+2
        keys=KEYS[1:3]+KEYS[4:]
    else: keys=KEYS
    for j,(k,l) in enumerate(keys):
        if cx+len(k)+len(l)+1>ix+inner: break
        g.put(cx,ry,k,'xstat xb'); g.put(cx+len(k)+1,ry,l,'xstat xmut'); cx+=len(k)+len(l)+3
    info=dict(width=width,x=x,y=y,height=height,cap=cap,namec=namec,room=rw-(namec+gap+keyw+gap),cut=selected_cut)
    return g,info

VARIANTS=[
 ('A','Today: 85 wide, anchored a sixth down, grows to its rows',dict(W=85,margin=0,anchor='sixth',bar=False),
  '<code>WIDTH = 85</code>, filling a narrower terminal; top at a sixth of the height; as tall as its rows, never over the hint bar. No description bar. The baseline.'),
 ('B','104 wide, a sixth down, grows to its rows, with the bar',dict(W=104,margin=2,anchor='sixth',bar=True),
  'Wide enough that the widest signature (46 cells, <code>:balance-checks new [account] [date] [balance]</code>) is never cut: half the row is 50. Shrinks to the terminal less 2 cells a side (92 at 96). Height rule and anchor as today, one row taller for the description bar.'),
 ('C','120 wide, fixed height from row 2, with the bar',dict(W=120,margin=4,anchor='fixed',bar=True),
  'Near full width: 4 cells a side at 128, the same margin at 96 (88 wide). Always the same height, from the row under the title bar to two above the hint bar, so it never jumps as typing filters the list; a short list leaves blank rows.'),
]
TERMS=[(128,30),(96,24)]
STATES=[('rest','TUI-082 empty state'),('bud','TUI-005 <code>:bud</code>')]
nid=95
sec=[]
sec.append('''<section class="dv-turn {{ themeClass }}" id="t-size">
<div class="dv-thd"><a class="dv-tid" href="#t-size">TUI-095–106</a><span class="dv-tname">PROTOTYPE — the palette's new fixed size (#1713)</span></div>
<p class="dv-sub">Throwaway cards for the decision ticket <i>TUI: the Command palette's new fixed size</i>. Each is drawn cell for cell (one character per terminal cell) from <code>docs/commands.md</code> and <code>palette.rs</code>'s column rules: name column as wide as the widest listed signature up to half the row, then the key column, then the description cut with <code>…</code>. The description bar (B, C) is a stand-in row on a lighter shade, ruled off from the hints line below it on the darker hint-bar shade, for <i>CORE: what the Command palette's description bar shows</i>: the selected Command's description, muted. Pick a row; the rest of this section goes when the mockup slice lands.</p>
<style>
.cg{font:400 9.5px/1.32 JetBrains Mono,ui-monospace,monospace;margin:0;padding:0;background:#fff;color:#201e1d;white-space:pre;letter-spacing:0}
.cg .dim{color:#d2cece}.cg .tb{background:#201e1d;color:#f3f2f2}.cg .hb{background:#eae7e7;color:#605d5d}.cg .hk{background:#9b9797;color:#fff}
.cg .pal{background:#fff;color:#201e1d}.cg .xb{font-weight:700}.cg .xmut{color:#9b9797}.cg .xacc{color:#ec3013}
.cg .xsel{background:#201e1d;color:#f3f2f2}.cg .xsel.xmut{color:#bab6b6}.cg .xsel.xacc{color:#ff8a73}
.cg .xbar{color:#605d5d;font-style:italic}
.cg .xdesc{background:#f7f5f5;color:#605d5d}.cg .xstat{background:#e4e0e0;color:#201e1d}.cg .xstat.xmut{color:#7d7979}.dk .cg .xstat.xmut{color:#9b9797}
.dk .cg .xdesc{background:#201e1d;color:#bab6b6}.dk .cg .xstat{background:#2c2928;color:#eae7e7}
.dk .cg{background:#161413;color:#eae7e7}.dk .cg .pal{background:#161413;color:#eae7e7}.dk .cg .dim{color:#3a3736}.dk .cg .xsel{background:#eae7e7;color:#161413}
.geo{font:400 10px/1.5 JetBrains Mono,monospace;color:#605d5d}
</style>''')
for vid,vname,v,vdesc in VARIANTS:
    sec.append(f'<div class="dv-rowhd">{vid} · {html.escape(vname)}</div><p class="dv-sub">{vdesc}</p><div class="dv-opts">')
    for (w,h) in TERMS:
        for st,stname in STATES:
            g,info=draw(v,w,h,st)
            cid=f'TUI-{nid:03d}'; nid+=1
            geo=f"{w}×{h} · palette {info['width']}×{info['height']} at ({info['x']},{info['y']}) · {info['cap']} rows · name {info['namec']} · description {info['room']}{' · signature cut' if info['cut'] else ''}"
            sec.append(f'''<div class="dv-opt" id="{cid}"><div class="dv-olabel"><a class="dv-oid" href="#{cid}">{cid}</a><span><b>{vid}, {w}×{h}.</b> {stname}</span></div>
<div class="dv-card"><pre class="cg">{g.html()}</pre></div><div class="geo">{geo}</div></div>''')
    sec.append('</div>')
sec.append('</section>\n')
print('\n'.join(sec))
