-- payload -> { state, peer, its undelivered bytes }; a negative count: that peer's instance is gone
if holder(role) ~= me then return { 0, '', 0 } end
local peer = holder(other)
if peer == '' then return { 1, '', 0 } end
if string.sub(peer, 1, 1) == 'w' then
  if publish(peer, 'm', ARGV[3]) == 0 then
    redis.call('DEL', P .. 'o:' .. other)
    forget(peer)
    return { 1, peer, -1 }
  end
else
  redis.call('RPUSH', P .. 'q:' .. peer, struct.pack('>BI4', 2, #ARGV[3]) .. ARGV[3])
  redis.call('EXPIRE', P .. 'q:' .. peer, 60)
  wake(peer)
end
local waiting = redis.call('INCRBY', P .. 'b:' .. peer, #ARGV[3])
redis.call('EXPIRE', P .. 'b:' .. peer, 120)
return { 1, peer, waiting }
