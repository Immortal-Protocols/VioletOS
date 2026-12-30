-- -> { peer, its undelivered bytes }
local peer = holder(other)
return { peer, peer ~= '' and tonumber(redis.call('GET', P .. 'b:' .. peer) or 0) or 0 }
