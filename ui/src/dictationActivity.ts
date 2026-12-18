import type { Activity } from './shell'

// The host supplies local calendar dates. Work in UTC on these date-only
// values so a 23- or 25-hour day never shifts a column in the chart.
const day = 86400000
const dateKey = (time: number) => new Date(time).toISOString().slice(0, 10)
const dateRange = new Intl.DateTimeFormat('en-US', { month:'short', day:'numeric', year:'numeric', timeZone:'UTC' })

export function weekOf(today:string, monday:boolean) {
  const time = Date.parse(today)
  const offset = (new Date(time).getUTCDay() + 7 - Number(monday)) % 7
  return time - offset * day
}

export function weeklyActivity(activity:Activity, start:number) {
  const days = Array.from({length:7}, (_, i) => {
    const time = start + i * day
    const key = dateKey(time)
    return { key, date:new Date(time), count:activity.days[key] ?? 0, future:key>activity.today }
  })
  return {
    days, start, before:start - day*7, after:start + day*7,
    range:dateRange.formatRange(days[0].date, days[6].date),
    total:days.reduce((sum,d)=>sum+d.count, 0),
    peak:Math.max(1, ...days.map(d=>d.count)),
  }
}

export function activityTotals(activity:Activity, monday:boolean) {
  const dates = Object.keys(activity.days)
  const first = dates.reduce((earliest, key)=>key < earliest ? key : earliest, activity.today)
  return {
    today:activity.days[activity.today] ?? 0,
    week:weeklyActivity(activity,weekOf(activity.today,monday)),
    active:dates.length,
    lifetime:dates.reduce((sum,key)=>sum+activity.days[key],0),
    first:weekOf(first,monday),
  }
}
