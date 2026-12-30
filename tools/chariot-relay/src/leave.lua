if holder(role) == me then
  redis.call('DEL', P .. 'o:' .. role)
  local peer = holder(other)
  if peer ~= '' then tell(peer, 'd', me) end
end
forget(me)
return 1
