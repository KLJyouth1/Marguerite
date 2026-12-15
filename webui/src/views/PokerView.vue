<template>
  <div class="control-stage poker-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ room ? room.name : t('poker.title') }}</h1>
        <p class="control-stage__subtitle">
          <template v-if="room">
            {{ t('poker.blinds', { sb: room.small_blind, bb: room.big_blind, street: streetLabel, pot: potTotal }) }}
          </template>
          <template v-else>{{ t('poker.hallSubtitle') }}</template>
        </p>
      </div>
      <div class="control-stage__actions" v-if="room">
        <button class="btn btn--ghost" @click="refresh">
          <Icon name="refresh" :size="16" /><span>{{ t('poker.refresh') }}</span>
        </button>
      </div>
    </header>

    <section v-if="error" class="poker-error">{{ error }}</section>

    <!-- 建桌 -->
    <section v-if="!room" class="poker-create">
      <input v-model="roomName" class="poker-input" :placeholder="t('poker.placeholder.roomName')" />
      <div class="poker-create__row">
        <input v-model="sb" class="poker-input" :placeholder="t('poker.placeholder.smallBlind')" />
        <input v-model="bb" class="poker-input" :placeholder="t('poker.placeholder.bigBlind')" />
      </div>
      <button class="btn btn--primary" :disabled="busy" @click="createAndStart">
        <Icon name="coins" :size="16" /><span>{{ busy ? t('poker.creating') : t('poker.createRoom') }}</span>
      </button>
    </section>

    <template v-else>
      <!-- 公共牌 -->
      <section class="poker-board">
        <div class="poker-section-title">{{ t('poker.board') }}</div>
        <div class="poker-board__cards">
          <div v-for="(c, i) in boardSlots" :key="i" class="poker-card" :class="cardClass(c)">
            <template v-if="c.rank"><span class="poker-card__rank">{{ rankLabel(c.rank) }}</span><span class="poker-card__suit">{{ suitLabel(c.suit) }}</span></template>
            <template v-else>{{ t('poker.toDeal') }}</template>
          </div>
        </div>
      </section>

      <!-- 玩家座位 -->
      <section class="poker-seats">
        <div v-for="p in room.players" :key="p.seat" class="poker-seat" :class="{ 'poker-seat--turn': isTurn(p.seat), 'poker-seat--folded': p.folded }">
          <div class="poker-seat__head">
            <span class="poker-seat__name">{{ p.name }} {{ p.seat === room.dealer_seat ? ' · ' + t('poker.dealer') : '' }} {{ p.is_human ? ' · ' + t('poker.you') : '' }}</span>
            <span class="poker-seat__tokens">Token {{ p.tokens }}</span>
          </div>
          <div class="poker-seat__cards">
            <div v-for="(c, i) in seatCards(p)" :key="i" class="poker-card" :class="cardClass(c)">
              <template v-if="c.rank"><span class="poker-card__rank">{{ rankLabel(c.rank) }}</span><span class="poker-card__suit">{{ suitLabel(c.suit) }}</span></template>
              <template v-else>{{ t('poker.hiddenCard') }}</template>
            </div>
          </div>
          <div class="poker-seat__badges">
            <span v-if="p.folded" class="poker-badge poker-badge--fold">{{ t('poker.folded') }}</span>
            <span v-if="p.all_in" class="poker-badge poker-badge--allin">{{ t('poker.allIn') }}</span>
            <span v-if="isTurn(p.seat)" class="poker-badge poker-badge--turn">{{ t('poker.acting') }}</span>
            <span v-if="p.committed > 0" class="poker-seat__committed">{{ t('poker.committed', { amount: p.committed }) }}</span>
          </div>
        </div>
      </section>

      <!-- 最近动作 / 结果 -->
      <section class="poker-log">
        <div v-if="room.last_action" class="poker-log__action">{{ t('poker.lastAction', { action: room.last_action }) }}</div>
        <div v-for="[seat, amount] in winners" :key="seat" class="poker-log__winner">
          {{ t('poker.won', { player: playerName(seat), amount }) }}
        </div>
      </section>

      <!-- 操作区 -->
      <section class="poker-actions">
        <template v-if="room.hand_over">
          <button class="btn btn--primary" :disabled="busy" @click="nextHand">{{ t('poker.nextHand') }}</button>
        </template>
        <template v-else-if="isMyTurn">
          <button class="btn btn--ghost" :disabled="busy" @click="act('fold')">{{ t('poker.action.fold') }}</button>
          <button class="btn btn--ghost" :disabled="busy || toCall > 0" @click="act('check')">{{ t('poker.action.check') }}</button>
          <button class="btn btn--primary" :disabled="busy || toCall <= 0" @click="act('call')">{{ t('poker.action.call', { amount: toCall }) }}</button>
          <input v-model="raiseTo" class="poker-input poker-input--raise" :placeholder="t('poker.action.raiseTo', { amount: room.street_high + room.min_raise })" />
          <button class="btn btn--primary" :disabled="busy || !raiseTo" @click="act('raise', Number(raiseTo))">{{ t('poker.action.raise') }}</button>
          <button class="btn" :disabled="busy" @click="act('all_in')">{{ t('poker.action.allIn') }}</button>
        </template>
        <div v-else class="poker-waiting">{{ t('poker.waiting', { name: currentName }) }}</div>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { ref, computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

const rpc = useRpcStore()
const { t } = useI18n()

interface PokerCard { rank: string; suit: string }
interface PokerPlayer {
  seat: number; name: string; tokens: number; committed: number; street_committed: number;
  folded: boolean; all_in: boolean; hole: [PokerCard | null, PokerCard | null]; is_human: boolean;
}
interface PokerPot { amount: number; eligible: number[] }
interface PokerRoom {
  id: string; name: string; players: PokerPlayer[]; board: PokerCard[]; street: string;
  dealer_seat: number; current_seat: number; small_blind: number; big_blind: number;
  street_high: number; min_raise: number; pots: PokerPot[]; started: boolean; hand_over: boolean;
  winners: [number, number][]; last_action: string;
}

const RANK_LABEL: Record<string, string> = {
  Two: '2', Three: '3', Four: '4', Five: '5', Six: '6', Seven: '7', Eight: '8', Nine: '9',
  Ten: 'T', Jack: 'J', Queen: 'Q', King: 'K', Ace: 'A',
}
const SUIT_LABEL: Record<string, string> = { Spades: 's', Hearts: 'h', Diamonds: 'd', Clubs: 'c' }
const RED_SUIT = new Set(['Hearts', 'Diamonds'])
const STREET_LABEL: Record<string, string> = {
  Preflop: 'poker.street.preflop',
  Flop: 'poker.street.flop',
  Turn: 'poker.street.turn',
  River: 'poker.street.river',
  Showdown: 'poker.street.showdown',
}

function rankLabel(r: string): string { return RANK_LABEL[r] ?? r }
function suitLabel(s: string): string { return SUIT_LABEL[s] ?? s }
function cardClass(c: PokerCard): string[] {
  if (!c.rank) return ['poker-card--empty']
  return RED_SUIT.has(c.suit) ? ['poker-card--red'] : ['poker-card--black']
}

const room = ref<PokerRoom | null>(null)
const roomName = ref(t('poker.default.roomName'))
const sb = ref('5')
const bb = ref('10')
const raiseTo = ref('')
const busy = ref(false)
const error = ref('')

const human = computed(() => room.value?.players.find((p) => p.is_human))
const humanSeat = computed(() => human.value?.seat ?? -1)
const isMyTurn = computed(() => !!room.value && !room.value.hand_over && room.value.current_seat === humanSeat.value)
const toCall = computed(() => (room.value && human.value ? room.value.street_high - human.value.street_committed : 0))
const potTotal = computed(() => room.value ? room.value.pots.reduce((s, p) => s + p.amount, 0) : 0)
const streetLabel = computed(() => {
  if (!room.value) return ''
  const key = STREET_LABEL[room.value.street]
  return key ? t(key) : room.value.street
})
const winners = computed(() => room.value?.winners ?? [])
const currentName = computed(() => room.value ? (room.value.players[room.value.current_seat]?.name ?? '…') : '…')

const boardSlots = computed<PokerCard[]>(() => {
  const b = room.value?.board ?? []
  const out = [...b]
  while (out.length < 5) out.push({ rank: '', suit: '' } as PokerCard)
  return out
})

function seatCards(p: PokerPlayer): PokerCard[] {
  const show = room.value?.hand_over || p.is_human
  if (show && p.hole) return p.hole.map((c) => c ?? { rank: '', suit: '' } as PokerCard)
  return [{ rank: '', suit: '' } as PokerCard, { rank: '', suit: '' } as PokerCard]
}

function isTurn(seat: number): boolean {
  return !!room.value && !room.value.hand_over && room.value.current_seat === seat
}

function playerName(seat: number): string {
  return room.value?.players[seat]?.name ?? t('poker.seat', { seat })
}

async function refresh() {
  if (!room.value) return
  try {
    const r = await rpc.call<PokerRoom>('poker.state', { roomId: room.value.id })
    room.value = r
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function createAndStart() {
  busy.value = true
  error.value = ''
  try {
    const created = await rpc.call<{ ok: boolean; roomId: string; error?: string }>('poker.create', {
      name: roomName.value.trim() || t('poker.default.roomName'),
      smallBlind: parseInt(sb.value, 10) || 5,
      bigBlind: parseInt(bb.value, 10) || 10,
    })
    if (!created.ok) { error.value = created.error || t('poker.createFailed'); return }
    await rpc.call('poker.join', { roomId: created.roomId, playerName: t('poker.default.human'), tokens: 1000, isHuman: true })
    await rpc.call('poker.join', { roomId: created.roomId, playerName: t('poker.default.bot1'), tokens: 1000, isHuman: false })
    await rpc.call('poker.join', { roomId: created.roomId, playerName: t('poker.default.bot2'), tokens: 1000, isHuman: false })
    await rpc.call('poker.start', { roomId: created.roomId })
    await rpc.call('poker.auto', { roomId: created.roomId })
    room.value = await rpc.call<PokerRoom>('poker.state', { roomId: created.roomId })
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

async function act(action: string, amount?: number) {
  if (!room.value) return
  busy.value = true
  error.value = ''
  try {
    await rpc.call('poker.action', {
      roomId: room.value.id,
      seat: humanSeat.value,
      action,
      amount: amount ?? null,
    })
    await rpc.call('poker.auto', { roomId: room.value.id })
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    await refresh()
  } finally {
    busy.value = false
  }
}

async function nextHand() {
  if (!room.value) return
  busy.value = true
  error.value = ''
  try {
    await rpc.call('poker.start', { roomId: room.value.id })
    await rpc.call('poker.auto', { roomId: room.value.id })
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.poker-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.poker-error { margin: var(--sp-4) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.poker-create { display: flex; flex-direction: column; gap: var(--sp-2); margin-top: var(--sp-4); padding: var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); max-width: 420px; }
.poker-create__row { display: flex; gap: var(--sp-2); }
.poker-input { padding: 9px 12px; border-radius: var(--radius-sm); border: 1px solid var(--border-strong); background: var(--bg); color: var(--text); font-size: var(--fs-xs); outline: none; }
.poker-input:focus { border-color: var(--accent); }
.poker-input--raise { width: 140px; }
.poker-board { margin-top: var(--sp-4); padding: var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.poker-section-title { font-size: var(--fs-2xs); color: var(--text-dim); margin-bottom: var(--sp-2); }
.poker-board__cards { display: flex; gap: var(--sp-2); }
.poker-seats { margin-top: var(--sp-4); display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: var(--sp-2); }
.poker-seat { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-3); }
.poker-seat--turn { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
.poker-seat--folded { opacity: 0.55; }
.poker-seat__head { display: flex; justify-content: space-between; align-items: center; }
.poker-seat__name { font-weight: 700; font-size: var(--fs-xs); }
.poker-seat__tokens { font-size: var(--fs-2xs); color: var(--text-dim); }
.poker-seat__cards { display: flex; gap: var(--sp-1); margin-top: var(--sp-2); }
.poker-seat__badges { display: flex; gap: var(--sp-1); flex-wrap: wrap; margin-top: var(--sp-2); }
.poker-badge { font-size: var(--fs-2xs); padding: 2px 8px; border-radius: var(--radius-pill); }
.poker-badge--fold { background: color-mix(in srgb, var(--danger) 12%, var(--card)); color: var(--danger); }
.poker-badge--allin { background: color-mix(in srgb, var(--ok) 12%, var(--card)); color: var(--ok); }
.poker-badge--turn { background: color-mix(in srgb, var(--accent) 12%, var(--card)); color: var(--accent); }
.poker-seat__committed { font-size: var(--fs-2xs); color: var(--text-dim); }
.poker-log { margin-top: var(--sp-4); padding: var(--sp-3) var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); font-size: var(--fs-xs); }
.poker-log__action { color: var(--text-dim); }
.poker-log__winner { margin-top: var(--sp-1); font-weight: 600; color: var(--accent); }
.poker-actions { margin-top: var(--sp-4); padding: var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); display: flex; gap: var(--sp-2); align-items: center; flex-wrap: wrap; }
.poker-waiting { font-size: var(--fs-xs); color: var(--text-dim); }
.poker-card { width: 46px; height: 62px; border-radius: var(--radius-sm); background: var(--card); border: 1px solid var(--hairline); display: inline-flex; flex-direction: column; align-items: center; justify-content: center; font-family: var(--font-mono, monospace); }
.poker-card--empty { border-style: dashed; color: var(--text-dim); font-size: var(--fs-2xs); }
.poker-card--red { color: var(--danger); }
.poker-card--black { color: var(--text); }
.poker-card__rank { font-size: var(--fs-md); font-weight: 700; line-height: 1; }
.poker-card__suit { font-size: var(--fs-2xs); line-height: 1; }
</style>
