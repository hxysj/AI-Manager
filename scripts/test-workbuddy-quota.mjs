import assert from "node:assert/strict"
import {
  formatCredits,
  parseWorkBuddyQuota
} from "../src/features/workbuddy/utils/quotaParser.js"

// 1. 完整 resourceSummary.Packages：按 CycleRemainCapacity 求和，不重复累加明细。
const summaryExact = parseWorkBuddyQuota({
  quotaRaw: {
    userResource: {
      code: 0,
      data: {
        resourceSummary: {
          Packages: [
            { PackageCode: "订阅包", CycleRemainCapacity: "800.50" },
            { PackageCode: "奖励包", CycleRemainCapacity: 120 },
            { PackageCode: "加量包", CycleRemainCapacity: "30.25" },
            { PackageCode: "异常负值", CycleRemainCapacity: -5 }
          ]
        },
        resources: [
          {
            ResourceId: "r1",
            PackageName: "订阅包",
            CycleRemainCapacity: "800.50"
          }
        ]
      }
    }
  }
})
assert.equal(summaryExact.hasData, true)
assert.equal(summaryExact.source, "summary")
assert.equal(summaryExact.remaining, 950.75)
assert.equal(summaryExact.total, null)
assert.equal(summaryExact.packages.length, 1)

// 2. 汇总缺字段时回退到有效明细（优先 SlicePeriodCapacityRemainPrecise）。
const fallback = parseWorkBuddyQuota({
  quotaRaw: {
    userResource: {
      code: 0,
      data: {
        resourceSummary: {
          Packages: [{ PackageCode: "缺值包" }]
        },
        resources: [
          {
            ResourceId: "d1",
            PackageName: "日额包",
            SlicePeriodCapacityRemainPrecise: "12.5"
          },
          {
            ResourceId: "d2",
            PackageName: "过期包",
            CycleRemainCapacity: "999",
            ExpireTime: "2020-01-01 00:00:00"
          }
        ]
      }
    }
  }
})
assert.equal(fallback.hasData, true)
assert.equal(fallback.source, "resources")
assert.equal(fallback.remaining, 12.5)

// 3. 企业账号：上限 - 已用量；-1 为不限量。
const entLimited = parseWorkBuddyQuota({
  isEnterprise: true,
  quotaRaw: {
    enterpriseUsage: { data: { limit_num: 1000, used_num: 250 } }
  }
})
assert.equal(entLimited.hasData, true)
assert.equal(entLimited.unlimited, false)
assert.equal(entLimited.remaining, 750)
assert.equal(entLimited.total, 1000)

const entUnlimited = parseWorkBuddyQuota({
  isEnterprise: true,
  quotaRaw: {
    enterpriseUsage: { data: { limitNum: -1, credit: 42 } }
  }
})
assert.equal(entUnlimited.hasData, true)
assert.equal(entUnlimited.unlimited, true)
assert.equal(entUnlimited.remaining, null)

// 4. 明确 0 余额 vs 无数据（未知）。
const zero = parseWorkBuddyQuota({
  quotaRaw: {
    userResource: {
      data: { resourceSummary: { Packages: [{ CycleRemainCapacity: 0 }] } }
    }
  }
})
assert.equal(zero.hasData, true)
assert.equal(zero.remaining, 0)

const empty = parseWorkBuddyQuota({ quotaQueryLastError: "timeout" })
assert.equal(empty.hasData, false)
assert.equal(empty.remaining, null)
assert.equal(empty.lastError, "timeout")
assert.equal(formatCredits(1234.5), "1,234.5")
assert.equal(formatCredits(null), "—")

console.log("test-workbuddy-quota: ALL PASSED")
