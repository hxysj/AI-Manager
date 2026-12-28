import assert from "node:assert/strict"
import {
  formatCredits,
  parseWorkBuddyQuota
} from "../src/features/workbuddy/utils/quotaParser.js"

const domestic = parseWorkBuddyQuota({
  quotaRaw: {
    userResource: {
      data: {
        CycleTotalCapacity: 1000,
        CycleRemainCapacity: 120,
        CycleResetTime: "2027-01-01 00:00:00"
      }
    },
    fetchedAt: 1700000000000
  },
  dosageNotifyZh: "额度即将用尽"
})

assert.equal(domestic.hasData, true)
assert.equal(domestic.total, 1000)
assert.equal(domestic.remaining, 120)
assert.equal(domestic.used, 880)
assert.equal(domestic.isLow, true)
assert.equal(domestic.resetAt, "2027-01-01 00:00:00")
assert.equal(domestic.notifyZh, "额度即将用尽")

const international = parseWorkBuddyQuota({
  quotaRaw: {
    userResource: {
      data: {
        packages: [
          { name: "订阅积分", type: "subscription", total: 500, used: 100 },
          { name: "赠送积分", type: "bonus", total: 200, remaining: 150 }
        ]
      }
    }
  }
})

assert.equal(international.hasData, true)
assert.equal(international.total, 700)
assert.equal(international.remaining, 550)
assert.equal(international.used, 150)
assert.equal(international.isLow, false)
assert.equal(international.packages.length, 2)

const empty = parseWorkBuddyQuota({ quotaQueryLastError: "timeout" })
assert.equal(empty.hasData, false)
assert.equal(empty.lastError, "timeout")
assert.equal(formatCredits(1234.5), "1,234.5")
assert.equal(formatCredits(null), "—")

console.log("test-workbuddy-quota: ALL PASSED")
