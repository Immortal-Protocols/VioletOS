// One instance per workspace actor. reserve synchronously commits admit.sql
// and returns true when the database granted 25 slots in the named pool.
export function workspaceQuota(reserve) {
  let month;
  const remaining = { shared: 0, owner: 0 };
  function take(utcMonth, pool) {
    if (remaining[pool] === 0) {
      if (!reserve(utcMonth, pool)) return false;
      remaining[pool] = 25;
    }
    remaining[pool]--;
    return true;
  }
  return function consume(utcMonth, isOwner) {
    if (month !== utcMonth) {
      month = utcMonth;
      remaining.shared = remaining.owner = 0;
    }
    return take(month, "shared") || (isOwner && take(month, "owner"));
  };
}
