import dumonts.hunspell.Hunspell;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;

/** Writes for each word whether Hunspell accepts it, and its corrections, to compare them with `rule/hunspell`.
 *  Usage: HunspellExporter <dictionary without extension> <list of words> <output> */
public class HunspellExporter {
  public static void main(String[] args) throws Exception {
    Hunspell hunspell = new Hunspell(Paths.get(args[0] + ".dic"), Paths.get(args[0] + ".aff"));
    try (PrintWriter output = new PrintWriter(args[2], StandardCharsets.UTF_8)) {
      for (String word : Files.readAllLines(Paths.get(args[1]))) {
        boolean isCorrect = hunspell.spell(word);
        output.print(word + "\t" + (isCorrect ? "1" : "0"));
        if (!isCorrect) {
          for (String correction : hunspell.suggest(word)) {
            output.print("\t" + correction);
          }
        }
        output.println();
      }
    }
  }
}
