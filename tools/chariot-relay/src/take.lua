-- ttl, most bytes, waiter or '' -> { state, frames }
local state = hold(ARGV[3])
if state ~= 1 then return { state, '' } end
local out, size, bytes = {}, 0, 0
local peer, seen = holder(other), redis.call('GET', P .. 's:' .. me) or ''
if peer ~= seen then
  local note = peer ~= '' and '{"peer":"up"}' or '{"peer":"down"}'
  out[1] = struct.pack('>BI4', 1, #note) .. note
end
redis.call('SET', P .. 's:' .. me, peer, 'EX', 120)
while size < tonumber(ARGV[4]) do
  local frame = redis.call('LPOP', P .. 'q:' .. me)
  if not frame then break end
  out[#out + 1] = frame
  size = size + #frame
  bytes = bytes + #frame - 5
end
delivered(me, bytes)
if #out == 0 and ARGV[5] ~= '' then
  redis.call('SET', P .. 'w:' .. me, ARGV[5], 'EX', 12)
end
return { 1, table.concat(out) }
