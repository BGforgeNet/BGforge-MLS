/** Native BAM decode ratios. Usage: pnpm bench:images SAMPLES BAM... */
import { runImageCommand } from "./fgimg.mts";
runImageCommand(["bench", ...process.argv.slice(2)]);
