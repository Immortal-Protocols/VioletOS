-- The rooms, in Redis. rooms.rs puts this in front of each script, so every
-- change to a room is atomic whichever instance makes it.
--
-- A connection's name says how to reach it:
--   w<instance: 12><random: 16>  a WebSocket held by that instance
--   p<role: 1><id>               a polling client; any instance may serve it
-- Keys, all under vr:{ROOM}: (one hash slot):
--   o:ROLE  the connection that holds the role now (expires unless refreshed)
--   b:CONN  bytes sent to it and not yet delivered
--   q:CONN  a polling client's inbox, as frames for its next recv
--   s:CONN  the peer a polling client was last told about
--   w:CONN  the recv request waiting for it: r<instance: 12><random: 16>
--   x:CONN  it was replaced: answer 410 instead of letting it back in
-- Channel vr:i:INSTANCE carries kind (1 byte), name (29 bytes) and data.
local P = 'vr:{' .. KEYS[1] .. '}:'
local role, me = ARGV[1], ARGV[2]
local other = role == 'phone' and 'mac' or 'phone'

local function holder(r) return redis.call('GET', P .. 'o:' .. r) or '' end
local function publish(name, kind, data)
  return redis.call('PUBLISH', 'vr:i:' .. string.sub(name, 2, 13), kind .. name .. data)
end
local function wake(conn)
  local waiter = redis.call('GET', P .. 'w:' .. conn)
  if waiter then
    redis.call('DEL', P .. 'w:' .. conn)
    publish(waiter, 'w', '')
  end
end
local function forget(conn)
  redis.call('DEL', P .. 'b:' .. conn, P .. 'q:' .. conn, P .. 's:' .. conn, P .. 'w:' .. conn)
end
-- False when the instance that held the connection is gone.
local function tell(conn, kind, data)
  if string.sub(conn, 1, 1) == 'w' then return publish(conn, kind, data) > 0 end
  wake(conn)
  return true
end
local function delivered(conn, bytes)
  if bytes > 0 and redis.call('DECRBY', P .. 'b:' .. conn, bytes) <= 0 then
    redis.call('DEL', P .. 'b:' .. conn)
  end
end
-- 1 when `me` holds its role (and keeps it for another ttl), 0 when it does not, -1 when it was replaced.
local function hold(ttl)
  if holder(role) == me then
    redis.call('EXPIRE', P .. 'o:' .. role, ttl)
    return 1
  end
  return redis.call('EXISTS', P .. 'x:' .. me) == 1 and -1 or 0
end
