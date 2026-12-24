import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.TreeSet;
import org.languagetool.AnalyzedSentence;
import org.languagetool.AnalyzedToken;
import org.languagetool.AnalyzedTokenReadings;
import org.languagetool.JLanguageTool;
import org.languagetool.Languages;

/**
 * Prints the readings of each word of the standard input after the disambiguation of LanguageTool. One line per word:
 * the word, its readings as "lemma/tag" and its marks ("!" immunized, "~" ignored by the speller), and an empty line
 * after each line of the input.
 *
 * Usage: java -cp (classpath of LanguageTool) ReadingExporter.java (language code)
 */
public class ReadingExporter {
    public static void main(String[] args) throws Exception {
        JLanguageTool languageTool = new JLanguageTool(Languages.getLanguageForShortCode(args[0]));
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream output = new PrintStream(System.out, false, "UTF-8");
        for (String line = reader.readLine(); line != null; line = reader.readLine()) {
            for (AnalyzedSentence sentence : languageTool.analyzeText(line)) {
                for (AnalyzedTokenReadings token : sentence.getTokensWithoutWhitespace()) {
                    if (token.isSentenceStart()) {
                        continue;
                    }
                    TreeSet<String> readings = new TreeSet<>();
                    for (AnalyzedToken reading : token) {
                        String tag = reading.getPOSTag();
                        if (tag != null && !tag.equals("SENT_END") && !tag.equals("PARA_END")) {
                            readings.add(reading.getLemma() + "/" + tag);
                        }
                    }
                    output.print(token.getToken() + "\t" + String.join(" ", readings) + "\t"
                        + (token.isImmunized() ? "!" : "") + (token.isIgnoredBySpeller() ? "~" : "") + "\n");
                }
            }
            output.print("\n");
        }
        output.flush();
    }
}
