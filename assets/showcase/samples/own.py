"""An invoice drawn by an agent from the `document` that `issue` returns with "pdf": false (own-design.json).

python3 own.py answer.json own.svg && rsvg-convert -f pdf -o own.pdf own.svg && verifactu check-pdf F2026-0002 own.pdf"""
import json,sys,html
d=json.load(open(sys.argv[1]))['result']['document']
A,INK,CREAM='#b3412e','#2a211d','#fbf4ea'
o=[]
def t(x,y,s,size=9,fill=INK,w=400,anchor='start',ls=0):
    o.append(f'<text x="{x}" y="{y}" font-family="Inter" font-size="{size}" font-weight="{w}" fill="{fill}" text-anchor="{anchor}" letter-spacing="{ls}">{html.escape(s)}</text>')
def wrap(s,n):
    out=['']
    for w in s.split():
        if len(out[-1])+len(w)+1>n and out[-1]: out.append(w)
        else: out[-1]=(out[-1]+' '+w).strip()
    return out
o.append(f'<rect width="595" height="842" fill="{CREAM}"/><rect width="196" height="842" fill="{A}"/>')
# QR card
o.append('<rect x="24" y="24" width="148" height="188" rx="10" fill="#fff"/>')
q=d['qr']; side=99.2
t(98,46,q['textAbove'],14,'#000',400,'middle')
o.append(f'<g transform="translate({98-side/2} 65) scale({side/q["modules"]})"><path shape-rendering="crispEdges" fill="#000" d="{q["svgPath"]}"/></g>')
t(98,197,q['textBelow'],14,'#000',400,'middle')
y=262
def party(p,y):
    t(28,y,p['heading'],7.5,'#ffd9c4',600,ls=1); y+=17
    t(28,y,p['name'],12,'#fff',600); y+=15
    for l in p['lines']+([p['contact']] if p['contact'] else []):
        for part in wrap(l,30): t(28,y,part,8.5,'#fff'); y+=12.5
    return y+22
y=party(d['seller'],y); y=party(d['customer'],y)
p=d['payment']; t(28,y,p['heading'],7.5,'#ffd9c4',600,ls=1); y+=17
for l in p['lines']: t(28,y,l,8 if len(l)>30 else 8.5,'#fff'); y+=13
# sun and waves
o.append('<circle cx="98" cy="742" r="30" fill="#f2b84b"/><path fill="#8f3021" d="M0 752c33-18 66-18 98 0s66 18 98 0v90H0z"/><path fill="#6f2418" d="M0 784c33-18 66-18 98 0s66 18 98 0v58H0z"/>')
L,R=226,567
t(L,52,d['title'],14,A,700,ls=3); t(L,72,d['numberText'],14,INK,600); t(R,72,d['issueDate']['text'],8.5,'#6d5d54',400,'end')
o.append(f'<rect x="{L}" y="96" width="{R-L}" height="24" rx="12" fill="#b51424"/>'); t((L+R)/2,111.5,d['testMarks']['banner'],8,'#fff',600,'middle')
c=d['columns']; X=[L,404,452,484,512,R]; y=178
for i,h in enumerate(c): t(X[i],y,h,6.8,A,600,'start' if i==0 else 'end',.4)
y+=12
for l in d['lines']:
    o.append(f'<path d="M{L} {y}H{R}" stroke="{A}" stroke-width=".6" opacity=".45"/>'); y+=20
    parts=wrap(l['description'],26); 
    for i,s in enumerate(parts): t(L,y+i*13,s,9.5,INK,500)
    for i,s in enumerate([l['quantity'],l['unitPrice']['text'],l['discount']['text'] if l['discount'] else '',l['tax'],l['amount']['text']]): t(X[i+1],y,s,9,INK,600 if i==4 else 400,'end')
    y+=13*(len(parts)-1)+16
o.append(f'<path d="M{L} {y}H{R}" stroke="{A}" stroke-width=".6" opacity=".45"/>'); y+=30
for s in d['summary']: t(380,y,s['label'],9,'#6d5d54'); t(R,y,s['text'],9,INK,400,'end'); y+=18
y+=6; o.append(f'<rect x="366" y="{y}" width="{R-366}" height="40" rx="8" fill="{A}"/>'); t(380,y+25,d['total']['label'],12,'#fff',600); t(R-12,y+25,d['total']['text'],14,'#fff',700,'end')
o.append(f'<text transform="translate(290 700) rotate(-38)" font-family="Inter" font-weight="700" font-size="14" fill="{A}" opacity=".3" letter-spacing="4">{d["testMarks"]["watermark"]}</text>')
t(L,812,d['footer'],8,'#6d5d54'); t(R,812,d['pageLabel'].format(page=1,pages=1),8,'#6d5d54',400,'end')
open(sys.argv[2],'w').write('<svg xmlns="http://www.w3.org/2000/svg" width="595pt" height="842pt" viewBox="0 0 595 842">'+''.join(o)+'</svg>')
