// The people's looks, apart from person.ts so the first picture's bundle can name them without loading the people.
export const looks = ['owner', 'ana', 'ben', 'kim', 'elder', 'young', 'ren', 'teen'] as const;
export type Look = typeof looks[number];
