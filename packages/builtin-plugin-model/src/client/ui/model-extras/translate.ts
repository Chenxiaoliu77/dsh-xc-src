import type { Translate } from './types'
import { locale } from '../../locales'

export const modelExtrasTranslate: Translate = (key, params) => (locale.text as Translate)(key, params)
