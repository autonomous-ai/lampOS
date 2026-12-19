/** One of the backend's settings: PAI_SCHOOL_<name>, or for one release the name it had before the rename (#9961):
    the same with LAMP in place of PAI. The new name wins; an empty one is no setting. */
const BRANDS = ['PAI', 'LAMP'];
export const setting = (name: string, env: NodeJS.ProcessEnv = process.env): string | undefined =>
  BRANDS.map((brand) => env[`${brand}_SCHOOL_${name}`]).find(Boolean) || undefined;
