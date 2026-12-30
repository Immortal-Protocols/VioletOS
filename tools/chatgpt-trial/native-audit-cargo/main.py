#!/bin/python3
"""QA-only, same native-audit slot. No installer or compiler/network capabilities."""
import threading
import violet
import audit_core

s = violet.Screen()
bg = violet.rgb(16,25,40)
fg = violet.rgb(220,240,245)
state = {'audit': {}, 'status': 'Read-only installed-file audit', 'busy': False, 'dirty': True}
lock = threading.Lock()


def job(action):
    with lock:
        if state['busy']:
            return
        state.update(busy=True, status='Working; existing apps untouched', dirty=True)
    def work():
        try:
            if action == 'audit':
                result = audit_core.audit()
                with lock:
                    state['audit'] = result
                message = 'Installed-file audit complete'
            elif action == 'build':
                receipt = audit_core.build()
                message = 'Build '+('PASS; receipt saved' if receipt['returncode']==0 else 'FAILED; logs saved')
            else:
                message = audit_core.run_installed_proof()
        except Exception as e:
            message = str(e)[:170]
            print('NATIVEAUDIT-ERROR '+str(e), flush=True)
        with lock:
            state.update(busy=False, status=message, dirty=True)
    threading.Thread(target=work, daemon=True).start()


def draw():
    with lock:
        rows = list(state['audit'].items())
        status, busy = state['status'], state['busy']
        state['dirty'] = False
    s.fill(bg)
    s.header('Native file audit')
    y = 250
    for name, v in rows:
        for text in [name, str(v['length'])+' bytes',
                     'expected '+str(v['expected'])[:24], str(v['expected'])[24:],
                     'actual '+v['actual'][:24], v['actual'][24:],
                     'MATCH' if v['expected']==v['actual'] else 'DIFF']:
            s.text_center(5,y,710,text,size=22,color=fg)
            y += 40
        y += 20
    # Fixed QA controls stay below the two unchanged audit panels.
    for i, label in enumerate(['Refresh audit', 'Build offline Cargo', 'Run installed proof']):
        s.button(30,900+i*90,660,70, 'Working...' if busy else label, size=28)
    for i in range(0, min(len(status),170), 48):
        s.text(25,1200+(i//48)*30,status[i:i+48],size=22,color=fg)
    s.show()


job('audit')
for e in violet.events(timeout=.2):
    if e is not None:
        if e.focus:
            job('audit')
        if e.down:
            for i, action in enumerate(['audit','build','run']):
                if e.inside(30,900+i*90,660,70):
                    job(action)
    with lock:
        dirty = state['dirty']
    if dirty:
        draw()
