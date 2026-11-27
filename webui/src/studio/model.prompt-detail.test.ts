import { describe, expect, it } from 'vitest'
import { compilePrompt, defaultStage } from './model'

const project = {
  brief: { logline: '', genre: '', style: 'cinematic', aspectRatio: '16:9' as const, language: 'en' },
  continuity: {
    characters: [
      {
        id: 'ying',
        name: 'Ying',
        identityAnchors: ['small mole under the left eye', 'waist-length black hair'],
      },
    ],
    props: [{ id: 'letter', name: 'plain sealed letter' }],
  },
}

describe('compilePrompt continuity constraints', () => {
  it('states hands, scripted letter and umbrella rules only for the relevant shot', () => {
    const result = compilePrompt(
      project,
      {
        title: 'S1',
        action: 'She waits on the pier.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
        characters: ['ying'],
        props: ['letter'],
      },
      defaultStage(),
    )
    const constraints = result.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(constraints).toContain('exactly two hands per visible person with five fingers each')
    expect(constraints).toContain('exactly one envelope/letter in frame')
    expect(constraints).toContain('no umbrellas, parasols or floating canopy in frame')
    expect(constraints).toContain('character anchors (must match exactly): small mole under the left eye; waist-length black hair')
    expect(constraints).toContain('moles/beauty marks only at the anchored positions')
    expect(constraints).toContain('exactly one small flat mark at each position')
    expect(constraints).toContain('same size in every frame')
  })

  it('does not add the mole rule when the shot has no characters', () => {
    const result = compilePrompt(
      project,
      { title: 'S7', action: 'An empty deck in the rain.', dialogue: '', audioNote: '', durationSec: 5 },
      defaultStage(),
    )
    const constraints = result.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(constraints).not.toContain('mole')
    expect(constraints).toContain('no human hands, arms or extra limbs in frame')
    expect(constraints).toContain('no unscripted envelopes, letters, notes or loose paper')
    expect(constraints).toContain('no umbrellas, parasols or floating canopy in frame')
  })

  it('only adds the umbrella physics rule when the shot actually has an umbrella', () => {
    const result = compilePrompt(
      project,
      {
        title: 'S3',
        action: 'She opens one umbrella and steps into the rain.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
        characters: ['ying'],
        props: ['umbrella'],
      },
      defaultStage(),
    )
    const constraints = result.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(constraints).toContain('exactly one umbrella named in the action')
    expect(constraints).toContain('hand and sleeve connected')
    expect(constraints).toContain('never floating, self-supporting or duplicated')
  })

  it('allows exactly the wax seal that the script calls for', () => {
    const result = compilePrompt(
      project,
      {
        title: 'S1',
        action: 'She slides a wax-sealed cream envelope from her sleeve and studies the red anchor seal.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
        characters: ['ying'],
        props: ['letter'],
      },
      defaultStage(),
    )
    const constraints = result.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(constraints).toContain('one red wax seal only, exactly as scripted')
    expect(constraints).not.toContain('plain unsealed paper')
  })

  it('does not suppress a note or torn paper that the action explicitly names', () => {
    const noteShot = compilePrompt(
      project,
      {
        title: 'S4',
        action: 'She unfolds a small note and reads it under a flickering bulb.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
        characters: ['ying'],
      },
      defaultStage(),
    )
    const noteConstraints = noteShot.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(noteConstraints).toContain('exactly one envelope/letter in frame')
    expect(noteConstraints).toContain('no wax seal')

    const tornShot = compilePrompt(
      project,
      {
        title: 'S7',
        action: 'Torn paper pieces and a broken wax seal float on black water.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
      },
      defaultStage(),
    )
    const tornConstraints = tornShot.blocks.find(block => block.id === 'constraints')?.text || ''
    expect(tornConstraints).toContain('only loose torn paper pieces')
    expect(tornConstraints).toContain('at most one broken wax seal')
    expect(tornConstraints).not.toContain('no unscripted envelopes')
  })

  it('carries the director annotation into the constraints block', () => {
    const result = compilePrompt(
      project,
      {
        title: 'S4',
        action: 'He reads the list.',
        dialogue: '',
        audioNote: '',
        durationSec: 5,
        note: 'The paper stays plain: no red wax seal.',
        props: ['list'],
      },
      defaultStage(),
    )
    expect(result.text).toContain('director annotation (must hold): The paper stays plain: no red wax seal.')
  })
})