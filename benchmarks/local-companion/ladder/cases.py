names=['counter','playlist','outbox']
titles=['Pocket Counter','Pocket Playlist','Pocket Outbox']
specs=[
'Counter starts at 0. Add and Undo change by one, floor zero. Preserve count across restarts. Show exact status "Count N". Buttons Add and Undo.',
'Three fixed tracks Dawn, Drift, Echo. Start Dawn paused. Next cycles tracks and preserves playing state. Toggle flips playing. Back cycles in reverse. Persist selected track across restarts but always start paused. Show exact status e.g. "Dawn paused" or "Echo playing". Buttons Next, Toggle, Back. Silent simulated player.',
'Offline order queue. Add creates next consecutive positive ID, starting at 1, and enqueues it. Fail simulates a failed sync, retaining the queue and counts. Send acknowledges only the oldest pending order, incrementing sent count once; sending empty is a no-op. Undo cancels newest pending order and never reuses an ID. Persist IDs, FIFO order and sent count on every mutation across restarts. Show exact status "Next N | Head H | Pending P | Sent S", using 0 for empty head. Buttons Add, Fail, Send, Undo. No actual network.']
buttons=[['Add','Undo'],['Next','Toggle','Back'],['Add','Fail','Send','Undo']]
