import { describe, expect, it } from 'vitest'

import { loginPath, safeNext } from './auth'

describe('safeNext', () => {
  it('keeps paths inside the app', () => {
    expect(safeNext('/books?book=3')).toBe('/books?book=3')
    expect(safeNext('/')).toBe('/')
  })

  it('sends everything else to the dashboard', () => {
    for (const bad of [null, '', 'books', 'https://evil.example', '//evil.example', '/\\evil.example']) {
      expect(safeNext(bad)).toBe('/')
    }
  })
})

describe('loginPath', () => {
  it('remembers the wanted page, except the dashboard', () => {
    expect(loginPath('/books?book=3')).toBe('/login?next=%2Fbooks%3Fbook%3D3')
    expect(loginPath('/')).toBe('/login')
  })
})
