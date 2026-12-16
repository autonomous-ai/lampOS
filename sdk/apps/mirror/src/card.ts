// The simulated lamp's test card (`pai sim`, `lamp-sim --kit`) carries the JPEG comment "simulated camera" right after its header, so a
// picture that is only that card can say so. A real camera's picture has no such comment.

/** Whether a base64 JPEG is the simulated lamp's test card: its comment is in the first 40 bytes. */
export const isTestPicture = (data: string): boolean => {
  try { return atob(data.slice(0, 64)).includes('simulated camera'); } catch { return false; }
};
