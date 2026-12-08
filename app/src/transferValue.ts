import { formatMoney } from "./format";
import { profileText } from "./labels";
import { NOT_FOR_SALE } from "./types";

/**
 * A player's transfer value as the editor shows it: the amount in the chosen currency, "Not for sale", or "None yet"
 * for this year's youth intake, which the game has not valued; null where the layout does not place it. The game
 * shows a range starting at this amount while its scouts do not know the player well.
 */
export function transferValueText(pounds: number | null | undefined): string | null {
  if (pounds === null || pounds === undefined) {
    return null;
  }
  if (pounds === NOT_FOR_SALE) {
    return profileText.notForSale;
  }
  if (pounds < 0) {
    return profileText.noValueYet;
  }
  return formatMoney(pounds);
}
