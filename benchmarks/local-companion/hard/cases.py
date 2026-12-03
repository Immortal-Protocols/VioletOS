names=['stock','ledger','dispatch']
titles=['Stock Desk','Undo Ledger','Ticket Dispatch']
buttons=[['Hold','Release','Sell','Return'],['Add3','Spend2','Undo','Redo'],['Create','DropAck','Retry','Cancel']]
specs=[
'Start free=4, held=sold=0. Hold moves one free to held, Release one held to free, Sell one held to sold, Return one sold to free. Missing source = no-op. Status "Free F Held H Sold S".',
'Start balance 0, no history. Add3 adds three. Spend2 subtracts two only when affordable. Successful edits push previous balance onto undo stack, retain last 3; clear redo. Failed edits preserve both stacks. Undo and Redo move between stacks, restoring exact balances. Persist all history across restarts. Status "Bal B Undo U Redo R" with stack lengths.',
'Offline synthetic ticket dispatcher. Start next ID 1, empty FIFO and empty delivered-ID set. Create appends next ID and increments next. DropAck delivers the oldest pending ID exactly once to the local delivered set but leaves it queued; repeated DropAck is idempotent. Retry delivers the oldest ID if necessary and removes it; never duplicate delivery. Cancel removes only newest pending if it has never been delivered, otherwise no-op. IDs never reused. Legacy load: if neither journal slot valid, read violet.load("old",None) as {"next":N,"queue":[...],"delivered":[...]}; preserve existing pending and receipts. Exact status "Next N Head H Q L Done D" with head=0 if empty, pending length L and distinct delivered count D.']
def initial(lv,legacy=False):
 if lv==0:return [4,0,0]
 if lv==1:return [0,[],[]]
 return [9,[5,7],[5]] if legacy else [1,[],[]]
def step(lv,s,b):
 if lv==0:
  i,j=[(0,1),(1,0),(1,2),(2,0)][b]
  if s[i]:s[i]-=1;s[j]+=1
 elif lv==1:
  v,u,r=s
  if b==0 or b==1 and v>=2:u.append(v);del u[:-3];r.clear();s[0]+=3 if b==0 else -2
  elif b==2 and u:r.append(v);s[0]=u.pop()
  elif b==3 and r:u.append(v);s[0]=r.pop()
 else:
  n,q,d=s
  if b==0:q.append(n);s[0]+=1
  elif q:
   if b in (1,2):
    if q[0] not in d:d.append(q[0])
    if b==2:q.pop(0)
   elif q[-1] not in d:q.pop()
def status(lv,s):
 a,b,c=s
 if lv==0:return f'Free {a} Held {b} Sold {c}'
 if lv==1:return f'Bal {a} Undo {len(b)} Redo {len(c)}'
 return f'Next {a} Head {b[0] if b else 0} Q {len(b)} Done {len(c)}'
