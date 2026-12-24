<script lang="ts">
  import type { Activity } from './shell'
  import { activityTotals, weeklyActivity } from './dictationActivity'
  import Icon from './Icon.svelte'

  let {activity, monday, calm, found}: {activity:Activity; monday:boolean; calm:boolean; found:boolean} = $props()
  let expanded = $state(false)
  // Null follows the current week, even across midnight. A week selected
  // explicitly stays put when the host delivers another completed take.
  let selected = $state<number | null>(null)
  const totals = $derived(activityTotals(activity, monday))
  const week = $derived(selected === null || selected >= totals.week.start
    ? totals.week : weeklyActivity(activity, Math.max(totals.first, selected)))
  const current = $derived(week.start === totals.week.start)
  const numbers = new Intl.NumberFormat('en-US')
  const label = new Intl.DateTimeFormat('en-US', {weekday:'short', timeZone:'UTC'})
  const metrics = $derived([
    {label:'Words today', value:totals.today},
    {label:'This week', value:totals.week.total},
    {label:'Lifetime words', value:totals.lifetime},
    {label:'Active days', value:totals.active}
  ])
</script>

<section class="activity" id="s-dictation_activity" class:found class:calm aria-label="Dictation activity">
  <button type="button" class="overview" aria-expanded={expanded} aria-controls="daily-counts"
    onclick={()=>{ expanded=!expanded; selected=null }}>
    <span class="signature"><Icon name="wave" size={22}/>Dictation</span>
    <span class="readings" aria-live="polite" aria-atomic="true">
      {#each metrics as metric}
        <span class="metric">
          <strong>{numbers.format(metric.value)}</strong>
          <span>{metric.label}</span>
        </span>
      {/each}
    </span>
    <span class="disclosure"><Icon name="down" size={15}/></span>
  </button>
  <div class="fold" id="daily-counts" inert={!expanded}>
    <div class="clip">
      {#if expanded || !calm}
        <div class="detail">
          <div class="strip">
            <span class="range" aria-live="polite">{week.range}
              <span>{numbers.format(week.total)} {week.total===1?'word':'words'}</span>
            </span>
            <div class="paging">
              <button aria-label="Previous week" disabled={week.start<=totals.first} onclick={()=>selected=week.before}><Icon name="previous" size={14}/></button>
              <button disabled={current} onclick={()=>selected=null}>This week</button>
              <button aria-label="Next week" disabled={current} onclick={()=>selected=week.after >= totals.week.start ? null : week.after}><Icon name="right" size={14}/></button>
            </div>
          </div>
          <ol aria-label="Daily word counts">
            {#each week.days as day}
              <li class:future={day.future} class:today={day.key===activity.today}>
                <time datetime={day.key} aria-current={day.key===activity.today?'date':undefined}>{label.format(day.date)} {day.date.getUTCDate()}</time>
                <span class="value" aria-label={day.future ? 'Upcoming' : undefined}>{day.future?'—':numbers.format(day.count)}</span>
                <span class="plot" aria-hidden="true">
                  {#if day.count}
                    <span style:height={Math.max(4,day.count*100/week.peak)+'%'}></span>
                  {/if}
                </span>
              </li>
            {/each}
          </ol>
          <p>{totals.active ? 'Counts update after each dictation. Activity stores only daily word totals on this PC.' : 'Your first completed dictation will appear here. Counts start with this version.'}</p>
        </div>
      {/if}
    </div>
  </div>
  {#if activity.sessionOnly || activity.unsaved}
    <p class="issue" role="status">{activity.sessionOnly ? 'Saved counts are unavailable. Showing activity since Sable started.' : 'Some counts haven’t been saved. Sable will retry after your next dictation.'}</p>
  {/if}
</section>

<style>
  .activity {container-type:inline-size;font-variant-numeric:tabular-nums}
  .overview {display:flex;align-items:center;width:100%;gap:18px;padding:14px 16px 14px 19px;text-align:left;border-radius:0}
  .overview:hover:not(:disabled) {background:var(--rail-row-hover);color:var(--text)}
  .overview:active:not(:disabled) {transform:none;background:var(--rail-row-selected)}
  .overview:focus-visible {outline-offset:-3px;border-radius:var(--r-card)}
  .signature {display:flex;align-items:center;gap:9px;font-size:14px;font-weight:610;letter-spacing:-.02em}
  .signature :global(svg) {color:var(--live-2);stroke-width:2}
  .readings {display:grid;flex:1;grid-template-columns:1.05fr 1.05fr 1.24fr .95fr}
  .metric {padding-left:clamp(10px,3.2cqw,26px);display:grid;gap:3px;align-content:center;font-size:12px;color:var(--text-2);line-height:1.35}
  .metric:first-child {border-left:1px solid var(--border)}
  .metric strong {font-size:20px;font-weight:590;line-height:1.17;letter-spacing:-.035em;color:var(--text)}
  .disclosure {display:grid;color:var(--text-2);transition:transform var(--tempo) var(--ease-out)}
  [aria-expanded=true] .disclosure {transform:rotate(-180deg)}
  .fold {display:grid;grid-template-rows:1fr;transition:grid-template-rows var(--tempo) var(--ease-out)}
  .fold[inert] {grid-template-rows:0fr}
  .clip {min-height:0;overflow:hidden}
  .detail {margin:0 18px;padding:13px 0 14px;border-top:1px solid var(--border)}
  .strip,.range,.paging {display:flex;gap:10px;align-items:center}
  .strip {justify-content:space-between}
  .range {font-size:13px;font-weight:590;letter-spacing:-.01em;flex-wrap:wrap;row-gap:2px}
  .range span {font-size:12px;color:var(--text-2);font-weight:460}
  .paging {gap:1px;flex:none}
  .paging button {min-width:27px;height:26px;padding:0 6px;color:var(--text-2);font-size:12px;font-weight:520}
  .paging button:hover:not(:disabled) {color:var(--text);background:var(--rail-row-selected)}
  .paging button:disabled {opacity:.56}
  ol {display:grid;grid-template-columns:repeat(7,minmax(0,1fr));gap:2px;padding:0;margin:13px 0;list-style:none}
  li {display:flex;flex-direction:column;align-items:center;gap:6px;padding:5px 0;border-radius:var(--c-md);font-size:12px}
  li:not(.future):hover {background:var(--rail-row-hover)}
  time {order:1;color:var(--text-2);font-size:11.5px}
  .value {font-weight:570}
  .plot {height:58px;width:100%;display:flex;align-items:end;justify-content:center;
    background:linear-gradient(to top,var(--border) 1px,transparent 1px,transparent 50%,var(--border-subtle) 50%,var(--border-subtle) calc(50% + 1px),transparent calc(50% + 1px))}
  .plot span {width:clamp(12px,3cqw,25px);border-radius:min(var(--c-xs),5px) min(var(--c-xs),5px) 1px 1px;
    background:color-mix(in srgb,var(--selection) 55%,var(--panel));transition:height var(--tempo) var(--ease-out)}
  .today .plot span {background:color-mix(in srgb,var(--selection) 65%,var(--live-2))}
  .today time {font-weight:650;color:var(--live-2)}
  .future,.future time {color:var(--text-3)}
  p {margin:0;color:var(--text-2);font-size:12px}
  .issue {padding:10px 18px;border-top:1px solid var(--border)}
  .calm .fold,.calm .disclosure,.calm .plot span {transition:none}
  @container (max-width:645px) {
    .overview {gap:10px;padding:13px 12px}
    .signature {flex-direction:column;gap:3px;font-size:12px}
    .metric {padding-left:10px;font-size:11px}
    .metric strong {font-size:18px}
  }
  @container (max-width:495px) {
    .readings {grid-template-columns:1fr 1fr;row-gap:12px}
    .metric:first-child {border:none}
    .strip {align-items:flex-start}
    .detail {margin:0 12px}
    time,.value {font-size:10.5px}
  }
</style>
