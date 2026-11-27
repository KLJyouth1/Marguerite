// 人格名与简介是核心侧的中文数据（core 的 AgentRecord.name / description）。
// 中文界面原样显示；其他语言下不让中文原样露出来：
// - 内置主智能体（agentId 为 main）：用登记好的译名与译好的简介；
// - 其他含中文的专家：名字退回「智能体 + 标识」，简介不显示（没有译名就不硬翻）；
// - 名字本身就是拉丁字母的专家（多为用户自建）不受影响。
// 这里只给出「该用哪段文字」的判定，文案本身在语言包里。

export interface PersonaTextSource {
  agentId: string
  name: string
  description?: string
}

export type LocalisedPersonaText =
  | { kind: 'raw'; value: string }
  | { kind: 'main-name' }
  | { kind: 'main-description' }
  | { kind: 'fallback-name'; id: string }
  | { kind: 'hidden' }

const CJK = /[\u3400-\u9fff\uf900-\ufaff]/

export function containsCJK(text: string): boolean {
  return CJK.test(text)
}

/** zh、zh-Hans、zh-Hant 都算中文界面。 */
export function isChineseLocale(locale: string): boolean {
  return /^zh(-|$)/i.test(locale.trim())
}

export function personaName(persona: PersonaTextSource, locale: string): LocalisedPersonaText {
  if (isChineseLocale(locale) || !containsCJK(persona.name)) {
    return { kind: 'raw', value: persona.name }
  }
  if (persona.agentId === 'main') return { kind: 'main-name' }
  return { kind: 'fallback-name', id: persona.agentId }
}

export function personaDescription(persona: PersonaTextSource, locale: string): LocalisedPersonaText {
  const description = (persona.description || '').trim()
  if (!description) return { kind: 'hidden' }
  if (isChineseLocale(locale) || !containsCJK(description)) {
    return { kind: 'raw', value: description }
  }
  if (persona.agentId === 'main') return { kind: 'main-description' }
  return { kind: 'hidden' }
}
