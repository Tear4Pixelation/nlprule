import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import org.languagetool.AnalyzedToken;
import org.languagetool.Languages;
import org.languagetool.tagging.Tagger;

/**
 * Prints the readings of the words in the standard input (one per line) as lines of word, lemma and tag. For languages
 * with a tagger which is not only a dictionary.
 *
 * Usage: java -cp (classpath of LanguageTool) TagExporter.java (language code)
 */
public class TagExporter {
    public static void main(String[] args) throws Exception {
        Tagger tagger = Languages.getLanguageForShortCode(args[0]).getTagger();
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream output = new PrintStream(System.out, false, "UTF-8");
        for (String word = reader.readLine(); word != null; word = reader.readLine()) {
            for (AnalyzedToken reading : tagger.tag(List.of(word)).get(0)) {
                if (reading.getPOSTag() != null) {
                    output.print(word + "\t" + reading.getLemma() + "\t" + reading.getPOSTag() + "\n");
                }
            }
        }
        output.flush();
    }
}
