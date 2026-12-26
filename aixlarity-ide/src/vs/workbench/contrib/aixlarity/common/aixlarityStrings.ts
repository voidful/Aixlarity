import { language, locale } from '../../../../base/common/platform.js';
import { wordsFor } from './aixlarityLocale.js';

// Keep model data and command IDs independent of the presentation language.
export const { text: aixText, fixed: aixLabel, chinese: aixChinese } = wordsFor(locale, language);
