-- ttl -> { state, replaced }
if redis.call('EXISTS', P .. 'x:' .. me) == 1 then return { -1, '' } end
local old = holder(role)
if old == me then return { 1, '' } end
redis.call('SET', P .. 'o:' .. role, me, 'EX', ARGV[3])
if old ~= '' then
  redis.call('SET', P .. 'x:' .. old, '1', 'EX', 60)
  tell(old, 'x', '')
  forget(old)
end
local peer = holder(other)
if peer ~= '' then
  if tell(peer, 'u', me) then
    -- Through the channel, so that it comes before anything the peer sends.
    tell(me, 'u', peer)
  else
    redis.call('DEL', P .. 'o:' .. other)
    forget(peer)
  end
end
return { 1, old }
