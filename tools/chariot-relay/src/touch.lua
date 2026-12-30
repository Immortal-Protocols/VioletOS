-- ttl, bytes delivered to `me` -> { state, peer }
local state = hold(ARGV[3])
if state == 1 then delivered(me, tonumber(ARGV[4])) end
return { state, holder(other) }
