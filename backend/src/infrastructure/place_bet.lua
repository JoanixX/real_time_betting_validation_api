-- KEYS: odds, balance, stream, closed, pending by match, pending by user, optional request key
-- ARGV: price, stake, ticket, user, match, selection
local signature = table.concat({ARGV[5],ARGV[6],ARGV[2],ARGV[1]}, ":")
if KEYS[7] ~= "" then
    local previous = redis.call("GET", KEYS[7])
    if previous then
        if previous:sub(37) ~= signature then return {-6, 0, ""} end
        return {2, 0, previous:sub(1, 36)}
    end
end
if redis.call("EXISTS", KEYS[4]) == 1 then return {-3, 0, ""} end
local price = redis.call("GET", KEYS[1])
if not price then return {-4, 0, ""} end
if not tonumber(price) or tonumber(price) > 4294967295 then return {-5, 0, ""} end
if price ~= ARGV[1] then return {-2, price, ""} end
local balance = redis.call("GET", KEYS[2])
if not balance or not (balance == "0" or balance:match("^[1-9]%d*$"))
   or tonumber(balance) > 9007199254740991 or tonumber(ARGV[2]) <= 0 then
    return {-5, 0, ""}
end
if tonumber(balance) < tonumber(ARGV[2]) then return {-1, balance, ""} end
redis.call("SCARD", KEYS[5])
redis.call("SCARD", KEYS[6])
redis.call("XADD", KEYS[3], "*", "bet_id", ARGV[3], "user_id", ARGV[4],
    "match_id", ARGV[5], "selection", ARGV[6], "amount", ARGV[2], "odds", ARGV[1])
redis.call("SADD", KEYS[5], ARGV[3])
redis.call("SADD", KEYS[6], ARGV[3])
redis.call("DECRBY", KEYS[2], ARGV[2])
if KEYS[7] ~= "" then
    redis.call("SET", KEYS[7], ARGV[3] .. signature, "EX", 86400)
end
return {1, 0, ""}
